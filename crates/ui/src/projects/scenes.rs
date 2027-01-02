//! The Scenes and Clips stages of the projects screen: plan the
//! narration's scenes, read and edit each scene's image prompt, draw the
//! images, draw one again and choose between the current image and the new
//! one; see the recurring people a scene shows with their reference
//! portraits, edit how one looks or draw their portrait again. Then
//! animate the images into clips: pick each scene's video model,
//! edit how it moves, and play, keep or discard each new clip. The scenes
//! are a grid of cards; the picked one opens in the inspector. Clips play in the system's
//! video player until the editor has its own.

use crate::empties;
use crate::kit::TextRoles as _;
use bardo_app::bardo_domain::{
    AnimatedScenes, AspectRatio, BackdropDirection, CameraField, CastKind, CastMember, ChangeOf,
    ChatTarget, ClipModel, ClipStep, DraftFinal, GuideRendererId, Job, JobFailureKind, JobId,
    JobState, Money, ProductId, ProductImageId, ProductImageKind, Scene, SceneClip, SceneImage,
    SceneKind, ScenePlan, SceneText, ScenesForm, ShotBackdrop, ShotColor, ShotFixRefused, ShotLook,
    ShotPlacement, TemplateKind, TypedText, UnseenKind, VideoProjectId,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use bardo_app::{
    Bardo, BudgetConsent, ClipsAsked, CodeKind, Control, CustomOrder, CustomSceneError, GuideOffer,
    GuidePlace, GuideUnavailable, PaidClips, SceneClipView, SceneError, SceneGuideError,
    SceneGuideView, SceneState, ScenesView, Stage, Step, Text, TourAnchor, scene_states,
    step_selection, waiting_scene,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, ObjectFit, SharedString, Window, div, img, rgb,
};

use super::custom_scenes::{Writings, order_writing};
use super::made_review::Made;
use super::{ProjectsScreen, PromptShown, clock, composed_scenes, muted, scene_chat};
use crate::appearance::look;
use crate::findings::notes_said;
use crate::guide;
use crate::icons::Lucide;
use crate::kit::{self, Tone};
use crate::layout;
use crate::parts::{
    Action, Collection, CollectionKeys, CollectionKind, Column, EmptyState, Fact, Headings,
    Inspector, InspectorHeading, InspectorSection, Notice, NoticeLine, Price, ScreenParts, State,
    Tile, Toolbar,
};
use crate::product_cutout::{CutoutChanged, CutoutPanel};
use crate::shell::tr;
use crate::spend::{
    About, amount_price, budget_question_about, check_refusal, crossing_notes, including,
    usual_price, written_and_checked_price,
};

/// A scene action that starts a paid job.
#[derive(Clone, Copy, Debug)]
pub(super) enum SceneAction {
    Plan {
        discard_images: bool,
    },
    DrawMissing,
    /// Compose the pictures an ad's composed scenes wait for (#278).
    ComposeMissing,
    /// Draw a backdrop for the project's product shots (#285).
    DrawBackdrop,
    Redraw(usize),
    /// Draw a cast member's portrait again.
    RedrawPortrait(usize),
    /// Draw a person's three-view sheet from their portrait (#680).
    DrawSheet(usize),
    /// Draw again every scene drawn in another style than the video's.
    RedrawRestyled,
    /// Draw again every scene that shows a person as an older portrait of
    /// theirs did, or was drawn without one.
    RedrawOldPortraits,
    AnimateMissing,
    Animate(usize),
    /// A new clip at full resolution, though the channel asks for drafts
    /// (#604).
    AnimateFull(usize),
    /// New clips though a stopped job holds this many paid for (#297).
    AnimateNew(ClipsAsked, usize),
    /// Animates, fetching as many clips paid for as the user was told
    /// (#297).
    AnimatePaid(ClipsAsked, usize),
    /// The final of the scene's approved draft (#604).
    Finish(usize),
    /// A new clip for one shot of the scene's guide, spliced into its clip
    /// (#645): scene, then shot.
    FixShot(usize, usize),
    /// Write every custom scene that waits, and go on with those that
    /// stopped (#742).
    WriteCustom(CodeKind),
    /// Write one custom scene from what it must show.
    CustomWrite(CodeKind, usize),
    /// Go on with one that stopped, for what is left of its cost.
    CustomGoOn(CodeKind, usize),
    /// Change a version of one as the inspector's field asks.
    CustomChange(CodeKind, usize, ChangeOf),
}

impl SceneAction {
    /// The clips it animates, fetching the ones paid for already (#297).
    fn clips_asked(self) -> Option<ClipsAsked> {
        match self {
            SceneAction::AnimateMissing => Some(ClipsAsked::Missing),
            SceneAction::Animate(index) => Some(ClipsAsked::Scene(index)),
            SceneAction::AnimateFull(index) => Some(ClipsAsked::SceneFull(index)),
            _ => None,
        }
    }
}

/// What a card for scenes with an out-of-date image says and does.
struct OutdatedScenes<'a> {
    /// Names the card's controls.
    id: &'static str,
    title: String,
    hint: String,
    about: bardo_app::GuideRef,
    estimate: Option<&'a bardo_app::SpendEstimate>,
    redraw: Text,
    action: SceneAction,
}

/// A scene's text of a plan, as saved. A motion prompt the scene does not
/// have is the planned one, or empty in plans without one: saving it
/// unchanged or empty keeps following it.
fn scene_text(plan: &ScenePlan, index: usize, text: SceneText) -> Option<String> {
    let scene = plan.scene(index).ok()?;
    Some(match text {
        SceneText::Image => scene.prompt().as_str().to_owned(),
        SceneText::Motion => scene
            .own_motion_prompt()
            .or(scene.planned_motion())
            .map(|prompt| prompt.as_str().to_owned())
            .unwrap_or_default(),
        SceneText::Cast(member) => {
            let member = plan.cast_member(member).ok()?;
            member.description().as_str().to_owned()
        }
        SceneText::Place(place) => plan.place(place).ok()?.description().as_str().to_owned(),
        SceneText::Camera(field) => scene.camera().get(field).to_owned(),
        // Its form has it, not the editor of a scene's texts.
        SceneText::Composed
        | SceneText::ThreeD
        | SceneText::Subject
        | SceneText::SubjectAside
        | SceneText::ScriptSubject
        | SceneText::Chat(_)
        | SceneText::Change(_)
        | SceneText::ChangeSent(_) => return None,
    })
}

impl ProjectsScreen {
    pub(super) fn load_scenes(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        match self.bardo.read(cx).scenes(id) {
            Ok(view) => {
                // The scene being edited went with a new plan, or its text
                // was written again with nothing typed over it yet.
                if let Some((id, index, text)) = self.editing_scene {
                    let plan = view.plan.as_ref().filter(|plan| plan.id == id);
                    let saved = plan.and_then(|plan| scene_text(plan, index, text));
                    let typed = self.scene_editor.read(cx).value();
                    let field = TypedText::Scene(id, index, text);
                    if saved.is_none_or(|saved| self.opened_on_earlier(field, &typed, &saved)) {
                        self.keep_unsaved(cx);
                        self.editing_scene = None;
                        self.scene_field_error = None;
                    }
                }
                self.leave_replanned_form(view.plan.as_ref().map(|plan| plan.id), cx);
                self.leave_replanned_custom(view.plan.as_ref().map(|plan| plan.id), cx);
                self.leave_replanned_three_d(view.plan.as_ref().map(|plan| plan.id), cx);
                self.scenes = Some(view);
                self.want_scene_frames(cx);
                self.settle_change_sent(cx);
                self.scene_guides = self.bardo.read(cx).scene_guides(id).unwrap_or_default();
                self.load_scene_chat(id, cx);
            }
            Err(error) => {
                self.scenes = None;
                self.scene_guides.clear();
                self.scenes_error = Some(error.message());
                self.scene_chat.reset();
            }
        }
    }

    /// Runs a scene action and shows what went wrong, if anything.
    pub(super) fn scene_action<T>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&bardo_app::Bardo, VideoProjectId) -> Result<T, SceneError>,
    ) -> Option<T> {
        let id = self.project?;
        let result = action(self.bardo.read(cx), id);
        self.scenes_error = result.as_ref().err().map(SceneError::message);
        self.load(window, cx);
        cx.notify();
        result.ok()
    }

    /// Animates, asking first when some of the clips are paid for already
    /// (#297).
    fn animate(&mut self, action: SceneAction, window: &mut Window, cx: &mut Context<Self>) {
        let paid = self.clips_paid(action, cx);
        if paid.is_none() {
            return self.run_scene(action, BudgetConsent::Ask, window, cx);
        }
        self.confirm_replan = false;
        self.scenes_ask = None;
        self.scenes_error = None;
        self.clips_paid_ask = paid.map(|paid| (action, paid));
        self.make_way_for_question(cx);
        cx.notify();
    }

    fn clips_paid(&self, action: SceneAction, cx: &Context<Self>) -> Option<PaidClips> {
        self.bardo
            .read(cx)
            .clips_paid_for(self.project?, action.clips_asked()?)
    }

    /// Fetches the clips paid for, or pays for new ones (`anew`), as the
    /// question on screen said. When the clips or their prices changed
    /// since it was asked (a job retried, another model picked), it is
    /// asked again, or goes away: nothing is paid for unasked.
    fn answer_paid_clips(&mut self, anew: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((action, shown)) = self.clips_paid_ask.take() else {
            return;
        };
        let now = self.clips_paid(action, cx);
        if let Some(asked) = action.clips_asked()
            && now.as_ref() == Some(&shown)
        {
            let action = match anew {
                true => SceneAction::AnimateNew(asked, shown.paid.len()),
                false => SceneAction::AnimatePaid(asked, shown.paid.len()),
            };
            return self.run_scene(action, BudgetConsent::Ask, window, cx);
        }
        self.clips_paid_ask = now.map(|now| (action, now));
        self.make_way_for_question(cx);
        self.load(window, cx);
        cx.notify();
    }

    /// Leaves a question about the scenes its room: open notices would hide
    /// its buttons, and so would the details where they lie over the list,
    /// or a list scrolled past it.
    fn make_way_for_question(&self, cx: &mut App) {
        crate::layout::fold_attention(cx);
        crate::layout::put_inspector_away(bardo_app::Destination::Videos, cx);
        self.made_review.over.set_offset(Default::default());
    }

    /// Whether a question stands over the scenes and waits for its answer.
    fn asks_over_scenes(&self, cx: &App) -> bool {
        self.confirm_replan || self.clips_paid_ask.is_some() || self.budget_ask(cx).is_some()
    }

    /// The step that passes a budget, while nothing typed holds it.
    fn budget_ask(&self, cx: &App) -> Option<&(SceneAction, bardo_app::SpendEstimate)> {
        (self.scenes_ask.as_ref()).filter(|(action, _)| self.waits_for_text(*action, cx).is_none())
    }

    /// Starts a paid scene job. Discarding images and going past a budget
    /// are asked in the panel instead of shown as errors.
    pub(super) fn run_scene(
        &mut self,
        action: SceneAction,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_replan = false;
        self.scenes_ask = None;
        self.clips_paid_ask = None;
        let Some(id) = self.project else {
            return;
        };
        if matches!(
            action,
            SceneAction::CustomWrite(..)
                | SceneAction::CustomGoOn(..)
                | SceneAction::CustomChange(..)
        ) {
            self.stay_on_custom();
        }
        let result = self.start_scene_job(id, action, consent, cx);
        self.scenes_error = match result {
            Ok(_) => {
                match action {
                    SceneAction::CustomWrite(_, index) => self.custom_write_started(index),
                    SceneAction::CustomChange(kind, index, of) => {
                        self.custom_change_sent((kind, index), of, cx);
                    }
                    _ => {}
                }
                None
            }
            Err(CustomSceneError::Scene(SceneError::WouldDiscardImages(_))) => {
                self.make_way_for_question(cx);
                self.confirm_replan = true;
                None
            }
            Err(CustomSceneError::Scene(SceneError::OverBudget(estimate))) => {
                self.make_way_for_question(cx);
                self.scenes_ask = Some((action, estimate));
                None
            }
            Err(error) => Some(error.message()),
        };
        self.load(window, cx);
        cx.notify();
    }

    fn start_scene_job(
        &self,
        id: VideoProjectId,
        action: SceneAction,
        consent: BudgetConsent,
        cx: &App,
    ) -> Result<JobId, CustomSceneError> {
        let bardo = self.bardo.read(cx);
        Ok(match action {
            SceneAction::Plan { discard_images } => bardo.plan_scenes(id, discard_images, consent),
            SceneAction::DrawMissing => bardo.generate_scene_images(id, consent),
            SceneAction::ComposeMissing => bardo.compose_missing_shots(id),
            SceneAction::DrawBackdrop => bardo.draw_shot_backdrop(id, consent),
            SceneAction::Redraw(index) => bardo.regenerate_scene_image(id, index, consent),
            SceneAction::RedrawPortrait(member) => bardo.redraw_cast_portrait(id, member, consent),
            SceneAction::DrawSheet(member) => bardo.draw_cast_sheet(id, member, consent),
            SceneAction::RedrawRestyled => bardo.redraw_restyled_scenes(id, consent),
            SceneAction::RedrawOldPortraits => bardo.redraw_scenes_with_old_portraits(id, consent),
            SceneAction::AnimateMissing => bardo.generate_missing_clips(id, consent),
            SceneAction::Animate(index) => bardo.generate_scene_clip(id, index, consent),
            SceneAction::AnimateFull(index) => bardo.generate_scene_clip_full(id, index, consent),
            SceneAction::AnimatePaid(asked, paid) => {
                bardo.animate_with_paid(id, asked, paid, consent)
            }
            SceneAction::AnimateNew(asked, _) => bardo.animate_anew(id, asked, consent),
            SceneAction::Finish(index) => bardo.finish_scene_draft(id, index, consent),
            SceneAction::FixShot(index, shot) => bardo.fix_scene_shot(id, index, shot, consent),
            SceneAction::WriteCustom(CodeKind::Page) => {
                return bardo.write_custom_scenes(id, consent);
            }
            SceneAction::WriteCustom(CodeKind::Script) => {
                return bardo.write_three_d_scenes(id, consent);
            }
            SceneAction::CustomWrite(kind, index) => {
                return self.start_custom(id, (kind, index), None, consent, cx);
            }
            SceneAction::CustomGoOn(kind, index) => {
                let order = CustomOrder::GoOn;
                return order_writing(bardo, id, (kind, index), order, consent);
            }
            SceneAction::CustomChange(kind, index, of) => {
                return self.start_custom(id, (kind, index), Some(of), consent, cx);
            }
        }?)
    }

    /// Whether the open editor of a scene holds edits.
    fn scene_unsaved(&self, cx: &App) -> bool {
        self.editing_scene.is_some_and(|(_, index, text)| {
            let typed = self.scene_editor.read(cx).value();
            self.scene_text(index, text)
                .is_some_and(|saved| saved.trim() != typed.trim())
        })
    }

    /// The text of scene `index` as saved.
    pub(super) fn scene_text(&self, index: usize, text: SceneText) -> Option<String> {
        scene_text(self.scenes.as_ref()?.plan.as_ref()?, index, text)
    }

    pub(super) fn edit_scene(
        &mut self,
        index: usize,
        field: SceneText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(plan) = self.scenes.as_ref().and_then(|view| view.plan.as_ref()) else {
            return;
        };
        let plan = plan.id;
        let Some(saved) = self.scene_text(index, field) else {
            return;
        };
        // Another's, being typed, waits for its turn.
        self.keep_unsaved(cx);
        let text = self.text_to_edit(TypedText::Scene(plan, index, field), saved);
        self.editing_scene = Some((plan, index, field));
        self.scene_field_error = None;
        self.scene_editor
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    /// The same as it is asked for by its button: the field opens where the
    /// text is read, maybe out of sight, and comes into view.
    pub(super) fn show_scene_field(
        &mut self,
        index: usize,
        field: SceneText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_scene(index, field, window, cx);
        self.made_review.reveal.set(true);
    }

    /// Keeps cast member `member` as a character of the video's project,
    /// or of the global library with `global`, with its portrait.
    fn save_cast_to_world(
        &mut self,
        member: usize,
        global: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).save_cast_to_world(id, member, global) {
            Ok(_) => self.scenes_error = None,
            Err(error) => self.scenes_error = Some(error.message()),
        }
        self.load_scenes(id, cx);
        self.who_appears
            .update(cx, |panel, cx| panel.show(Some(id), window, cx));
        cx.notify();
    }

    /// Keeps place `place` of the plan as a place of the video's project,
    /// or of the global library with `global` (#338).
    fn save_place_to_world(
        &mut self,
        place: usize,
        global: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).save_place_to_world(id, place, global) {
            Ok(_) => self.scenes_error = None,
            Err(error) => self.scenes_error = Some(error.message()),
        }
        self.load_scenes(id, cx);
        self.who_appears
            .update(cx, |panel, cx| panel.show(Some(id), window, cx));
        cx.notify();
    }

    fn save_scene_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((plan, index, field)) = self.editing_scene else {
            return;
        };
        let text = self.scene_editor.read(cx).value();
        let saved = self.scene_action(window, cx, |bardo, id| match field {
            SceneText::Image => bardo.edit_scene_prompt(id, index, &text),
            SceneText::Motion => bardo.edit_scene_motion_prompt(id, index, &text),
            SceneText::Cast(member) => bardo.edit_cast_description(id, member, &text),
            SceneText::Place(place) => bardo.edit_place_description(id, place, &text),
            SceneText::Camera(field) => bardo.edit_scene_camera(id, index, field, &text),
            // `editing_scene` never holds one: `scene_text` has none.
            SceneText::Composed
            | SceneText::ThreeD
            | SceneText::Subject
            | SceneText::SubjectAside
            | SceneText::ScriptSubject
            | SceneText::Chat(_)
            | SceneText::Change(_)
            | SceneText::ChangeSent(_) => Err(SceneError::Busy),
        });
        match saved {
            Some(_) => {
                self.editing_scene = None;
                self.settle_text(TypedText::Scene(plan, index, field));
                self.scene_field_error = None;
            }
            None => {
                // A field problem is shown under the editor.
                if let Some(Text::SceneFieldError(error)) = self.scenes_error {
                    self.scene_field_error = Some(error);
                    self.scenes_error = None;
                }
            }
        }
    }

    /// The Scenes and Clips stages: the toolbar, what happened, the scenes
    /// as a grid of cards, and the picked scene in the inspector.
    pub(super) fn scene_parts(
        &self,
        stage: Stage,
        parts: &mut ScreenParts,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.scenes.as_ref() else {
            let bardo = self.bardo.read(cx);
            parts.notices.extend(
                self.scenes_error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element()),
            );
            return;
        };
        let states = scene_states(view, stage);
        let selected = self.shown_scene(&states);
        self.hold_opened_scene(selected, &states);
        let (mut tools, under) = self.scenes_tools(stage, view, &states, cx);
        // Before the first plan its action stands where the scenes will.
        let first_plan = view.plan.is_none().then(|| {
            let plan = (tools.actions.iter())
                .position(|action| action.id == ElementId::from("plan-scenes"))
                .map(|at| tools.actions.remove(at));
            let info = tools.info.take();
            self.no_scenes(stage, view, plan, info, cx)
        });
        // A bar with nothing left in it is not drawn.
        let bare = tools.controls.is_empty() && tools.facts.is_empty() && tools.actions.is_empty();
        parts.tools = (first_plan.is_none() || !bare).then_some(tools);
        (parts.attention.notices).extend(self.scenes_warnings(stage, view, cx));
        parts.notices.extend(self.scenes_notices(stage, view, cx));
        // What the leading action passes for the first time.
        parts.notices.extend(under);
        // The AI checks open from their button in the toolbar (#899).
        parts
            .notices
            .extend(self.render_made_checks(Made::of(stage), cx));
        parts.scroll = Some(self.made_review.over.clone());
        let mut grid = self.scene_grid(stage, view, &states, selected, cx);
        if first_plan.is_some() {
            grid.empty = first_plan;
        }
        parts.collection = Some(grid);
        parts.inspector = view.plan.as_ref().and(selected).map(|index| {
            let hidden = layout::scene_inspector_hidden(cx);
            let inspector = kit::lead::built(!hidden, || self.scene_inspector(stage, index, cx));
            if states[index] != SceneState::Review || !hidden {
                return inspector;
            }
            let n = (index + 1).to_string();
            let says = self
                .bardo
                .read(cx)
                .text_with(Text::InspectorReview, &[("n", &n)]);
            inspector.decides(says)
        });
        self.scene_chat_parts(selected, parts, cx);
        if let Some(plan) = &view.plan {
            parts.content.push(self.render_provenance(
                &plan.generation,
                TemplateKind::ImagePrompt,
                PromptShown::ScenePlan,
                cx,
            ));
        }
    }

    /// Keeps the scene the stage opened on by itself, and brings it into
    /// the list's sight as it opens.
    fn hold_opened_scene(&self, shown: Option<usize>, states: &[SceneState]) {
        let picked = self
            .selected_scene
            .is_some_and(|index| index < states.len());
        if picked || self.opened_scene.get() == shown {
            return;
        }
        self.opened_scene.set(shown);
        let rows = self.shown_scenes(states);
        if let Some(row) = shown.and_then(|shown| rows.iter().position(|row| *row == shown)) {
            self.scene_scroll.scroll_to_item(row);
        }
    }

    /// The scene in the inspector: the picked one, else the one the stage
    /// opened on while it has something left, else the one that waits
    /// ([`waiting_scene`]).
    fn shown_scene(&self, states: &[SceneState]) -> Option<usize> {
        self.selected_scene
            .filter(|index| *index < states.len())
            .or_else(|| {
                let left = |index: &usize| states.get(*index).is_some_and(|s| s.is_pending());
                self.opened_scene.get().filter(left)
            })
            .or_else(|| waiting_scene(states))
    }

    /// The scene in the inspector, as `shown_scene` picks it.
    pub(super) fn shown_scene_index(&self, states: &[SceneState]) -> Option<usize> {
        self.shown_scene(states)
    }

    /// The scenes on screen, in order: every one, or those with something
    /// left.
    fn shown_scenes(&self, states: &[SceneState]) -> Vec<usize> {
        (0..states.len())
            .filter(|index| !self.pending_only || states[*index].is_pending())
            .collect()
    }

    /// Shows scene `index` in the inspector, on screen in the list even when
    /// it has nothing left to do.
    pub(super) fn pick_scene(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected_scene = Some(index);
        self.follow_scene_chat(index, cx);
        // From its number on, wherever the last scene was left.
        self.inspector_scroll.set_offset(Default::default());
        let shown = self.scenes.as_ref().map(|view| {
            let states = scene_states(view, Stage::Scenes);
            self.shown_scenes(&states)
        });
        if let Some(row) = shown.and_then(|shown| shown.iter().position(|shown| *shown == index)) {
            self.scene_scroll.scroll_to_item(row);
        }
        self.show_scene_details(cx);
        cx.notify();
    }

    /// The scene was picked, or what was asked for is in its details:
    /// where they lie over the scenes they open. In the reading view the
    /// scene opens in its place instead.
    pub(super) fn show_scene_details(&self, cx: &mut Context<Self>) {
        if !crate::layout::scenes_form(cx).opens_in_place() {
            crate::layout::show_in_inspector(bardo_app::Destination::Videos, cx);
        }
    }

    /// ↑/↓, Home and End over the scenes: the inspector follows the selection.
    fn step_scene(&mut self, stage: Stage, step: Step, cx: &mut Context<Self>) {
        let Some(view) = self.scenes.as_ref() else {
            return;
        };
        let states = scene_states(view, stage);
        let shown = self.shown_scenes(&states);
        if let Some(index) = step_selection(&shown, self.shown_scene(&states), step) {
            self.selected_scene = Some(index);
            self.follow_scene_chat(index, cx);
            if let Some(row) = shown.iter().position(|shown| *shown == index) {
                self.scene_scroll.scroll_to_item(row);
            }
            self.show_scene_details(cx);
            cx.notify();
        }
    }

    /// Enter over the scenes: the selected scene's new image (Scenes) or
    /// clip (Clips) replaces the current one, when one waits for review.
    fn accept_shown(&mut self, stage: Stage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.scenes.as_ref() else {
            return;
        };
        let states = scene_states(view, stage);
        let Some(index) = self.shown_scene(&states) else {
            return;
        };
        if states[index] != SceneState::Review {
            return;
        }
        if stage == Stage::Clips {
            self.scene_action(window, cx, |bardo, id| bardo.accept_scene_clip(id, index));
        } else if waits_as_custom(view, index) {
            self.custom_action(window, cx, |bardo, id| bardo.use_new_page(id, index));
        } else {
            self.scene_action(window, cx, |bardo, id| bardo.accept_scene_image(id, index));
        }
    }

    /// Saves how scenes are shown, for every video, and shows them that
    /// way at once; a failed save says so with the stage's other errors.
    fn set_scenes_view(
        &mut self,
        view: bardo_app::bardo_domain::ScenesView,
        cx: &mut Context<Self>,
    ) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.set_scenes_view(view);
            cx.notify();
            saved
        });
        match saved {
            Ok(()) => {
                let bardo = self.bardo.read(cx);
                let (style, scenes) = (bardo.ui_style(), bardo.scenes_form());
                crate::layout::show(style, scenes, cx);
            }
            Err(_) => self.scenes_error = Some(Text::ScenesViewNotSaved),
        }
        cx.notify();
    }

    /// The stage's toolbar, as data: the filter and the view at its start;
    /// at its end what the next stage is expected to cost and what the
    /// stage does to every scene (plan them and draw the missing images,
    /// or animate the missing clips), the next step last. With it, what
    /// goes under the bar as notices: the budgets the leading action
    /// passes for the first time.
    fn scenes_tools(
        &self,
        stage: Stage,
        view: &ScenesView,
        states: &[SceneState],
        cx: &mut Context<Self>,
    ) -> (Toolbar, Vec<AnyElement>) {
        let (actions, info) = if stage == Stage::Clips {
            self.clips_actions(view, cx)
        } else {
            self.scenes_actions(view, cx)
        };
        let bardo = self.bardo.read(cx);
        let pending = states.iter().filter(|state| state.is_pending()).count();
        // A version's carried scenes say so in their own notice.
        let can_place = view
            .version
            .as_ref()
            .is_some_and(|version| version.can_place);
        let mut tools = Toolbar::default();
        if !states.is_empty() {
            // Where the toolbar is too short for all it holds, how many
            // scenes there are is left to the list itself.
            // Shorter still, the filter is one button with a menu.
            let pick = || {
                cx.listener(|this, index: &usize, _, cx| {
                    this.pending_only = *index == 1;
                    cx.notify();
                })
            };
            let picked = Some(usize::from(self.pending_only));
            let filter = |id: &'static str, counted: bool, menu: bool| {
                let all = bardo.text(Text::FilterAll);
                let all = if counted {
                    format!("{all} {}", states.len())
                } else {
                    all.into_owned()
                };
                let waiting = format!("{} {pending}", bardo.text(Text::FilterPending));
                let names = [SharedString::from(all), SharedString::from(waiting)];
                let filter = if menu {
                    kit::choice_select(id, names, picked, false, pick())
                } else {
                    kit::segmented(id, names, picked, pick(), cx).into_any_element()
                };
                kit::anchor(TourAnchor::Control(Control::ScenesFilter), filter).into_any_element()
            };
            let place = tools.controls.len();
            tools
                .shorter
                .push((place, filter("scene-filter-short", false, false)));
            tools
                .barest
                .push((place, filter("scene-filter-menu", true, true)));
            tools.controls.push(filter("scene-filter", true, false));
            // The scenes as a table or a gallery, for every video: the
            // same choice as Settings › Appearance. In a window too
            // narrow for the gallery the table shows, and the gallery's
            // segment says so.
            let shown = crate::layout::scenes_form(cx);
            // Each view as its icon, named in its tooltip: the toolbar
            // keeps to one line beside the inspector (#399).
            let views: Vec<kit::Segment> = ScenesForm::ALL
                .iter()
                .map(|form| {
                    let off = crate::layout::form_gives_way(*form, cx);
                    let name = if off {
                        bardo
                            .text(match form {
                                ScenesForm::Reading => Text::ScenesViewReadingNarrow,
                                ScenesForm::Table | ScenesForm::Gallery => {
                                    Text::ScenesViewGalleryNarrow
                                }
                            })
                            .into_owned()
                    } else {
                        format!(
                            "{}: {}",
                            bardo.text(Text::ScenesViewSwitch),
                            bardo.text(Text::ScenesViewName(form.view()))
                        )
                    };
                    kit::Segment::from(name)
                        .icon(match form {
                            ScenesForm::Table => Lucide::Table,
                            ScenesForm::Gallery => Lucide::LayoutGrid,
                            ScenesForm::Reading => Lucide::TextAlignStart,
                        })
                        .disabled(off)
                })
                .collect();
            let picked = ScenesForm::ALL.iter().position(|form| *form == shown);
            let pick = || {
                cx.listener(|this, index: &usize, _, cx| {
                    if let Some(form) = ScenesForm::ALL.get(*index) {
                        this.set_scenes_view(form.view(), cx);
                    }
                })
            };
            let switch = kit::segmented("scenes-view", views.clone(), picked, pick(), cx);
            // Where the toolbar is too short for the switch and its
            // actions, one button with the views in its menu (#637).
            tools.shorter.push((
                tools.controls.len(),
                kit::anchor(
                    TourAnchor::Control(Control::ScenesViewSwitch),
                    kit::segmented_menu("scenes-view-menu", views, picked, pick()),
                )
                .into_any_element(),
            ));
            tools.controls.push(
                kit::anchor(TourAnchor::Control(Control::ScenesViewSwitch), switch)
                    .into_any_element(),
            );
        }
        // Scenes without a narration yet (a new version's) say so in
        // their own notice.
        if view.narration.is_some() && view.stale && !can_place {
            // Fitting keeps the pictures; else only planning again.
            let (why, page) = if view.can_fit {
                (Text::ScenesStaleFit, guide::refs::SCENES_FIT)
            } else {
                (Text::ScenesStale, guide::refs::SCENES_REPLAN)
            };
            tools.controls.push(
                kit::chip(Tone::Warning, tr(bardo, Text::ScenesStaleTag), cx).into_any_element(),
            );
            tools.controls.push(
                guide::info(bardo, "scenes-stale-info", tr(bardo, why), page).into_any_element(),
            );
        }
        // What the next stage is expected to cost: the clips still to
        // animate, said on the stage before theirs.
        if stage == Stage::Scenes
            && view.plan.is_some()
            && let Some(estimate) = view
                .clips
                .missing_estimate
                .as_ref()
                .filter(|estimate| estimate.total() > Money::default())
        {
            tools.facts.push(
                Fact::labeled(
                    bardo.text_with(
                        Text::counted(
                            view.clips.missing.len(),
                            Text::ScenesNextClipsOne,
                            Text::ScenesNextClips,
                        ),
                        &[("n", &view.clips.missing.len().to_string())],
                    ),
                    // A draft's final is said beside it (#617).
                    bardo.about_with_finals(
                        estimate,
                        view.clips
                            .missing_finals
                            .as_ref()
                            .map(|finals| finals.total()),
                    ),
                )
                .figure(),
            );
        }
        // Composed scenes (#473): those waiting for their clip, and the
        // values Bardo's own check flags.
        if stage == Stage::Scenes {
            let waiting = view.to_compose.len();
            if waiting > 0 {
                tools.facts.push(Fact::labeled(
                    tr(bardo, Text::ComposedFactToCompose),
                    SharedString::from(waiting.to_string()),
                ));
            }
            // Custom ones (#742): those to write, and those that wait for
            // their clip, which is free.
            let holds = view.custom.holds();
            // 3D ones (#735): those that wait for the user, and those to
            // draw.
            let in_3d = view.three_d.holds();
            for (n, text) in [
                (
                    in_3d.to_set_up + in_3d.words_changed,
                    Text::ThreeDFactToSetUp,
                ),
                (in_3d.to_draw + in_3d.not_drawn, Text::ThreeDFactToDraw),
                (
                    view.custom.to_write.len() + view.three_d.written.to_write.len(),
                    Text::CustomFactToWrite,
                ),
                (holds.to_film + holds.not_filmed, Text::CustomFactToFilm),
            ] {
                if n > 0 {
                    tools.facts.push(Fact::labeled(
                        tr(bardo, text),
                        SharedString::from(n.to_string()),
                    ));
                }
            }
            let flagged = view.composed.flagged() + view.custom.flagged() + view.three_d.flagged();
            if flagged > 0 {
                tools.facts.push(Fact::labeled(
                    tr(bardo, Text::ComposedFactFlagged),
                    SharedString::from(flagged.to_string()),
                ));
            }
        }
        // The stage's AI checks, with their open notes (#899).
        if let Some(checks) = self.made_checks_button(stage, false, cx) {
            tools.shorter.extend(
                (self.made_checks_button(stage, true, cx))
                    .map(|short| (tools.controls.len(), short)),
            );
            tools.controls.push(checks);
        }
        let bardo = self.bardo.read(cx);
        tools.actions = actions;
        tools.info = Some(info);
        // Two actions may pass the same budget: said once.
        let mut crossings: Vec<SharedString> = Vec::new();
        for crossing in (tools.actions.iter())
            .flat_map(|action| &action.price)
            .flat_map(|price| &price.crossings)
        {
            if !crossings.contains(crossing) {
                crossings.push(crossing.clone());
            }
        }
        let mut under = crossing_notes(crossings, cx);
        // Nothing to animate under the economy mode: said where the
        // estimate would be.
        if stage == Stage::Clips
            && tools.actions.is_empty()
            && view.plan.is_some()
            && view.clips.mode.animated() == AnimatedScenes::None
        {
            under.push(
                kit::notice_line(
                    "clips-economy",
                    NoticeLine::new(Tone::Info, tr(bardo, Text::ClipsEconomy)),
                    cx,
                )
                .into_any_element(),
            );
        }
        // What brings the scenes onto the narration is the next step, at
        // the bar's end.
        tools.actions.extend(self.onto_the_narration(view, cx));
        (tools, under)
    }

    /// Plan (again) and draw the missing images, as actions (the one that
    /// leads last), with the leading one's cost line and the info mark
    /// that says what the stage does.
    fn scenes_actions(
        &self,
        view: &ScenesView,
        cx: &mut Context<Self>,
    ) -> (Vec<Action>, AnyElement) {
        let held = self.held_for(SceneAction::DrawMissing, cx);
        let bardo = self.bardo.read(cx);
        let busy = view.is_busy();
        let plan = view.plan.as_ref();
        let missing = view.missing_images();
        let stale = view.stale;
        // Only the leading action is primary: planning while there is no
        // plan or it is stale and cannot be fitted, else drawing the
        // missing images.
        let can_place = view
            .version
            .as_ref()
            .is_some_and(|version| version.can_place);
        let can_plan = !busy && !view.is_animating() && view.narration.is_some() && !view.too_long;
        // A plan that cannot be asked for leads nothing; nor does one whose
        // scenes can be fitted, which keeps their pictures.
        let plans_first = (plan.is_none() || (stale && !can_place && !view.can_fit)) && can_plan;
        let draws = missing > 0 && !busy;
        // Each action says its own price, whichever leads (#875).
        let priced = |estimate: Option<&bardo_app::SpendEstimate>, checked: bool, with: Text| {
            let price = estimate.and_then(|estimate| usual_price(bardo, estimate));
            including(bardo, price, checked, with)
        };
        let plan_action = can_plan.then(|| {
            Action::on(
                "plan-scenes",
                tr(
                    bardo,
                    if plan.is_some() {
                        Text::ReplanScenes
                    } else {
                        Text::PlanScenes
                    },
                ),
                kit::lead_if(plans_first, kit::Lead::NextStep),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.run_scene(
                        SceneAction::Plan {
                            discard_images: false,
                        },
                        BudgetConsent::Ask,
                        window,
                        cx,
                    )
                }),
            )
            .icon(IconName::RefreshCw)
            .anchor(TourAnchor::Control(Control::ScenesPlan))
            .price(priced(
                view.plan_estimate.as_ref(),
                view.plan_reviews.follows,
                Text::PlanReviewIncluded,
            ))
        });
        // Only composed pictures are missing: making them is free, so
        // the action asks for no key and shows no cost. Shown beside
        // drawing too, so composing never waits on a key.
        // Composed scenes that wait for their clip are made by the same
        // job (#473).
        let shots = view.missing_shots.len()
            + view
                .to_compose
                .iter()
                .filter(|index| !view.missing_shots.contains(index))
                .count();
        let compose_action = (shots > 0 && !busy).then(|| {
            Action::on(
                "compose-scene-shots",
                bardo.text_with(Text::ComposeScenes, &[("n", &shots.to_string())]),
                kit::Rank::Secondary,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.run_scene(SceneAction::ComposeMissing, BudgetConsent::Ask, window, cx);
                }),
            )
            .icon(IconName::Frame)
            .anchor(TourAnchor::Control(Control::ComposeNow))
        });
        // Paid: off, and saying why, while the scenes are out of date.
        let draw_leads = !(plans_first || stale);
        let draw_action = draws.then(|| {
            let draw = Action::on(
                "generate-scene-images",
                bardo.text_with(
                    Text::counted(
                        missing,
                        Text::GenerateSceneImagesOne,
                        Text::GenerateSceneImages,
                    ),
                    &[("n", &missing.to_string())],
                ),
                kit::lead_if(draw_leads, kit::Lead::NextStep),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.run_scene(SceneAction::DrawMissing, BudgetConsent::Ask, window, cx);
                }),
            )
            .price(priced(
                view.images_estimate.as_ref(),
                view.reviews.follows,
                Text::PictureReviewIncluded,
            ))
            .disabled(held);
            // Beside what leads it folds to its icon and its amount, so a
            // short bar never cuts the leading one.
            if draw_leads {
                draw
            } else {
                draw.icon(Lucide::Image)
            }
        });
        let hint = match (view.narration, plan) {
            (None, _) => tr(bardo, Text::ScenesNoNarration),
            // With a plan the notice above says it; the hint is about the
            // images still to draw.
            (Some(_), None) if view.too_long => tr(bardo, Text::ScenesNarrationTooLong),
            (Some(_), None) => SharedString::from(bardo.text_with(
                Text::PlanScenesHint,
                &[("n", &view.template.number.to_string())],
            )),
            (Some(_), Some(_)) => {
                let (pictures, biller) = bardo.picture_maker(self.project);
                SharedString::from(bardo.text_with(
                    Text::SceneImagesHint,
                    &[("pictures", &pictures), ("provider", biller)],
                ))
            }
        };
        // The one that leads goes last, at the bar's end.
        let mut actions: Vec<Action> = compose_action
            .into_iter()
            .chain(plan_action)
            .chain(draw_action)
            .collect();
        if plans_first {
            actions.sort_by_key(|action| action.id == ElementId::from("plan-scenes"));
        }
        // Custom scenes are written once nothing is left to plan or draw,
        // or beside it.
        let written_first = !plans_first && !draws && !stale;
        let mut custom = self.custom_tools(written_first, cx);
        // A 3D scene takes minutes of this computer: after what is written,
        // and it leads once that is done.
        custom.extend(self.three_d_tools(written_first && custom.is_empty(), cx));
        match written_first {
            true => actions.extend(custom),
            false => {
                actions.splice(0..0, custom);
            }
        }
        let info = guide::info(bardo, "scenes-info", hint, guide::refs::SCENES_PLAN);
        // What the tour lights as planning: the action, or, while
        // nothing can be planned, the mark that says why.
        let info = if actions.iter().any(|action| action.anchor.is_some()) {
            info.into_any_element()
        } else {
            kit::anchor(TourAnchor::Control(Control::ScenesPlan), info).into_any_element()
        };
        (actions, info)
    }

    /// Animate every scene without a clip, as the stage's action, with
    /// its cost line and the info mark that says what the stage does.
    fn clips_actions(
        &self,
        view: &ScenesView,
        cx: &mut Context<Self>,
    ) -> (Vec<Action>, AnyElement) {
        let held = self.held_for(SceneAction::AnimateMissing, cx);
        let bardo = self.bardo.read(cx);
        let missing = view.clips.missing.len();
        // The mode says which scenes the action animates (#248).
        let label = match view.clips.mode.animated() {
            AnimatedScenes::Hook => Text::AnimateHookClips,
            AnimatedScenes::None | AnimatedScenes::All => Text::AnimateMissingClips,
        };
        let animates = missing > 0 && !view.is_busy();
        let price = (view.clips.missing_estimate.as_ref())
            .and_then(|estimate| usual_price(bardo, estimate));
        let action = animates.then(|| {
            Action::on(
                "animate-missing-clips",
                bardo.text_with(label, &[("n", &missing.to_string())]),
                kit::lead_if(held.is_none(), kit::Lead::NextStep),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.animate(SceneAction::AnimateMissing, window, cx);
                }),
            )
            .anchor(TourAnchor::Control(Control::ClipsAnimate))
            .price(match price {
                None => (view.clips.missing_paid > 0)
                    .then(|| Price::said(tr(bardo, Text::ClipsPaidFree))),
                price => including(
                    bardo,
                    price,
                    view.clip_reviews.follows,
                    Text::ClipReviewIncluded,
                ),
            })
            .disabled(held)
        });
        let info = guide::info(
            bardo,
            "clips-info",
            tr(bardo, Text::ClipsHint),
            guide::refs::CLIPS_ANIMATE,
        );
        // With nothing to animate the tour lights the mark that says
        // what the stage does.
        let info = if action.is_some() {
            info.into_any_element()
        } else {
            kit::anchor(TourAnchor::Control(Control::ClipsAnimate), info).into_any_element()
        };
        (action.into_iter().collect(), info)
    }

    /// Why scene `index`'s picture was not drawn. It shows while the job
    /// that failed to draw it may still be trying again.
    pub(super) fn scene_failure(&self, index: usize, kind: JobFailureKind) -> Text {
        self.scenes
            .as_ref()
            .map_or(Text::JobFailureKindName(kind), |view| {
                view.scene_failure(index, kind)
            })
    }

    /// Why a button that pays for an image or a clip is held back, for its
    /// tooltip: the scenes are out of date (#262). `None` while it can run.
    pub(super) fn held(&self, cx: &App) -> Option<SharedString> {
        let view = self.scenes.as_ref().filter(|view| view.stale)?;
        let placed = view
            .version
            .as_ref()
            .is_some_and(|version| version.can_place);
        // What brings the scenes onto the narration, by what the stage
        // offers: a narration first, placing, fitting, or planning again.
        let why = if view.narration.is_none() {
            Text::ScenesNoNarration
        } else if placed {
            Text::ScenesPaidHeldVersion
        } else if view.can_fit {
            Text::ScenesPaidHeld
        } else {
            Text::ScenesPaidHeldReplan
        };
        Some(tr(self.bardo.read(cx), why))
    }

    /// Why the button of `action` is held back: the scenes are out of date,
    /// or it would go by a saved text that has edits.
    fn held_for(&self, action: SceneAction, cx: &App) -> Option<SharedString> {
        self.held(cx).or_else(|| self.waits_for_text(action, cx))
    }

    /// The text not saved that `action` would pay for without, as the reason
    /// to wait for it (#953).
    pub(super) fn waits_for_text(&self, action: SceneAction, cx: &App) -> Option<SharedString> {
        let view = self.scenes.as_ref()?;
        let plan = view.plan.as_ref()?;
        let draws = |indexes: &[usize]| {
            self.waits_for(cx, |index, text| match text {
                // A scene with a form of another kind not saved would be drawn
                // for nothing.
                SceneText::Image
                | SceneText::Composed
                | SceneText::Subject
                | SceneText::ScriptSubject => indexes.contains(&index),
                SceneText::Cast(member) => (indexes.iter())
                    .filter_map(|index| plan.scene(*index).ok())
                    .any(|scene| scene.cast().contains(&member)),
                SceneText::Place(place) => (indexes.iter())
                    .filter_map(|index| plan.scene(*index).ok())
                    .any(|scene| scene.place() == Some(place)),
                SceneText::Motion
                | SceneText::Camera(_)
                | SceneText::ThreeD
                | SceneText::SubjectAside
                | SceneText::Chat(_)
                | SceneText::Change(_)
                | SceneText::ChangeSent(_) => false,
            })
        };
        match action {
            SceneAction::DrawMissing => draws(&plan.missing_images()),
            SceneAction::Redraw(index) => draws(&[index]),
            SceneAction::RedrawRestyled => draws(&view.restyled),
            SceneAction::RedrawOldPortraits => draws(&view.old_portraits),
            SceneAction::RedrawPortrait(member) | SceneAction::DrawSheet(member) => {
                self.waits_for(cx, |_, text| text == SceneText::Cast(member))
            }
            SceneAction::AnimateMissing => self.waits_for_clips(&view.clips.missing, cx),
            SceneAction::Animate(index)
            | SceneAction::AnimateFull(index)
            | SceneAction::FixShot(index, _) => self.waits_for_clip_text(index, cx),
            SceneAction::AnimateNew(asked, _) | SceneAction::AnimatePaid(asked, _) => match asked {
                ClipsAsked::Missing => self.waits_for_clips(&view.clips.missing, cx),
                ClipsAsked::Scene(index) | ClipsAsked::SceneFull(index) => {
                    self.waits_for_clip_text(index, cx)
                }
            },
            SceneAction::WriteCustom(kind) => {
                let to_write = Writings::of(view, kind).to_write;
                self.waits_for(cx, |index, text| match text {
                    // One turned composed is written for nothing.
                    SceneText::Composed => plan.scene(index).is_ok_and(|s| kind.is_shown(s)),
                    // It starts over the page a change is typed for, too.
                    SceneText::Subject | SceneText::ScriptSubject | SceneText::Change(_) => {
                        to_write.contains(&index)
                    }
                    _ => false,
                })
            }
            // Each is written from what the scene must show. *Write it*
            // saves that first; the question about a budget comes after.
            SceneAction::CustomWrite(kind, index)
            | SceneAction::CustomGoOn(kind, index)
            | SceneAction::CustomChange(kind, index, _) => self.waits_for(cx, |of, text| {
                of == index
                    && match text {
                        SceneText::Subject => kind == CodeKind::Page,
                        SceneText::ScriptSubject => kind == CodeKind::Script,
                        _ => false,
                    }
            }),
            // Planning says what it replaces, a draft's final goes by the
            // draft, and the rest reads none of these texts.
            SceneAction::Plan { .. }
            | SceneAction::ComposeMissing
            | SceneAction::DrawBackdrop
            | SceneAction::Finish(_) => None,
        }
    }

    fn waits_for_clip_text(&self, index: usize, cx: &App) -> Option<SharedString> {
        self.waits_for_clips(&[index], cx)
    }

    /// As `waits_for_text`, for the clips of the scenes `indexes`.
    fn waits_for_clips(&self, indexes: &[usize], cx: &App) -> Option<SharedString> {
        let plan = self.scenes.as_ref()?.plan.as_ref()?;
        self.waits_for(cx, |index, text| {
            indexes.contains(&index)
                && match text {
                    SceneText::Motion
                    | SceneText::Camera(_)
                    | SceneText::Composed
                    | SceneText::Subject
                    | SceneText::ScriptSubject => true,
                    // A scene with no motion of its own moves by it.
                    SceneText::Image => (plan.scene(index))
                        .is_ok_and(|scene| scene.motion_prompt() == scene.prompt()),
                    SceneText::Cast(_)
                    | SceneText::Place(_)
                    | SceneText::ThreeD
                    | SceneText::SubjectAside
                    | SceneText::Chat(_)
                    | SceneText::Change(_)
                    | SceneText::ChangeSent(_) => false,
                }
        })
    }

    fn fit_scenes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The scenes are kept: a question about replacing them is over.
        self.confirm_replan = false;
        self.scenes_ask = None;
        self.clips_paid_ask = None;
        let Some(id) = self.project else {
            return;
        };
        self.scenes_error = self
            .bardo
            .read(cx)
            .fit_scenes(id)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// After a new narration of the same text, fitting the scenes to it,
    /// which keeps every image and clip; on a version, placing the
    /// original's scenes on its own.
    fn onto_the_narration(&self, view: &ScenesView, cx: &Context<Self>) -> Vec<Action> {
        if view.is_busy() || view.is_animating() {
            return Vec::new();
        }
        let bardo = self.bardo.read(cx);
        let fit = view.can_fit.then(|| {
            Action::on(
                "fit-scenes",
                tr(bardo, Text::FitScenes),
                kit::Lead::NextStep,
                cx.listener(|this, _: &ClickEvent, window, cx| this.fit_scenes(window, cx)),
            )
        });
        let place = (view.version.as_ref())
            .is_some_and(|version| version.can_place)
            .then(|| {
                Action::on(
                    "place-scenes",
                    tr(bardo, Text::PlaceScenes),
                    kit::Lead::NextStep,
                    cx.listener(|this, _: &ClickEvent, window, cx| this.place_scenes(window, cx)),
                )
                .anchor(TourAnchor::Control(Control::ScenesPlace))
            });
        fit.into_iter().chain(place).collect()
    }

    fn place_scenes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.scenes_error = self
            .bardo
            .read(cx)
            .place_scenes(id)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// On a version: that the original's scenes wait to be placed on its
    /// narration, or, once placed, the scenes worth a look.
    fn placed_scenes(&self, view: &ScenesView, cx: &Context<Self>) -> Option<Notice> {
        let version = view.version.as_ref()?;
        let bardo = self.bardo.read(cx);
        let seconds = |duration: std::time::Duration| format!("{:.1}", duration.as_secs_f64());
        let hint = || {
            guide::note(
                bardo,
                "place-scenes-more",
                tr(bardo, Text::PlaceScenesHint),
                guide::refs::SCENES_PLACE,
                cx,
            )
        };
        if version.can_place {
            return Some(
                Notice::brief(
                    "place-scenes",
                    Tone::Info,
                    tr(bardo, Text::PlaceScenesTitle),
                )
                .body(hint()),
            );
        }
        if version.notes.is_empty() {
            return None;
        }
        let plan = view.plan.as_ref()?;
        let lines: Vec<SharedString> = version
            .notes
            .iter()
            .filter_map(|(index, note)| {
                let scene = plan.scenes().get(*index)?;
                let label = bardo.text_with(
                    Text::SceneLabel,
                    &[
                        ("n", &(index + 1).to_string()),
                        ("start", &clock(scene.start)),
                        ("end", &clock(scene.end)),
                    ],
                );
                let what = match note {
                    bardo_app::bardo_domain::PlacedScene::PastClip { clip, .. } => {
                        bardo.text_with(Text::PlacedScenePastClip, &[("clip", &seconds(*clip))])
                    }
                    bardo_app::bardo_domain::PlacedScene::Stretched { was, now } => bardo
                        .text_with(
                            Text::PlacedSceneStretched,
                            &[("was", &seconds(*was)), ("now", &seconds(*now))],
                        ),
                    bardo_app::bardo_domain::PlacedScene::Dropped => {
                        bardo.text(Text::PlacedSceneDropped).into_owned()
                    }
                };
                Some(SharedString::from(format!("{label}: {what}")))
            })
            .collect();
        let short = bardo.text_with(Text::AttentionPlaced, &[("n", &lines.len().to_string())]);
        Some(
            Notice::new(
                "placed-scenes",
                Tone::Warning,
                short,
                tr(bardo, Text::PlacedScenesTitle),
            )
            .body(
                v_flex()
                    .gap_1()
                    .text_caption()
                    .children(lines.into_iter().map(|line| div().child(line))),
            )
            .body(hint()),
        )
    }

    /// The scenes whose image is in another style than the video's (#259):
    /// how many, why it matters behind the ⓘ, and one button that draws
    /// them again, with what it costs.
    fn restyled(&self, view: &ScenesView, cx: &Context<Self>) -> Option<Notice> {
        if view.restyled.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let style =
            crate::style_in_use::look_name(bardo, &view.style, view.learned_style.as_deref());
        let card = OutdatedScenes {
            id: "restyled",
            title: bardo.text_with(
                Text::ScenesRestyled,
                &[("n", &view.restyled.len().to_string())],
            ),
            hint: bardo.text_with(Text::ScenesRestyledHint, &[("style", &style)]),
            about: guide::refs::SCENES_STYLE,
            estimate: view.restyle_estimate.as_ref(),
            redraw: Text::RedrawRestyled,
            action: SceneAction::RedrawRestyled,
        };
        Some(self.outdated(view, card, cx))
    }

    /// The scenes whose image shows a person as an older portrait of
    /// theirs did, or was drawn without their portrait (#269): how many,
    /// why behind the ⓘ, and one button that draws them again, with what
    /// it costs.
    fn old_portraits(&self, view: &ScenesView, cx: &Context<Self>) -> Option<Notice> {
        if view.old_portraits.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let card = OutdatedScenes {
            id: "old-portraits",
            title: bardo.text_with(
                Text::ScenesOldPortraits,
                &[("n", &view.old_portraits.len().to_string())],
            ),
            hint: bardo.text(Text::ScenesOldPortraitsHint).into_owned(),
            about: guide::refs::SCENES_CAST,
            estimate: view.old_portraits_estimate.as_ref(),
            redraw: Text::RedrawOldPortraits,
            action: SceneAction::RedrawOldPortraits,
        };
        Some(self.outdated(view, card, cx))
    }

    /// A notice about scenes whose image is out of date in one way: its
    /// title with the count, the why, and the button that draws them again
    /// with what that costs.
    fn outdated(
        &self,
        view: &ScenesView,
        outdated: OutdatedScenes<'_>,
        cx: &Context<Self>,
    ) -> Notice {
        let held = self.held_for(outdated.action, cx);
        let bardo = self.bardo.read(cx);
        let busy = view.is_busy() || view.is_animating();
        let estimate = outdated
            .estimate
            .filter(|_| !busy)
            .and_then(|estimate| usual_price(bardo, estimate));
        let action = outdated.action;
        let mut notice =
            Notice::brief(outdated.id, Tone::Warning, outdated.title).body(guide::note(
                bardo,
                SharedString::from(format!("scenes-{}-more", outdated.id)),
                SharedString::from(outdated.hint),
                outdated.about,
                cx,
            ));
        // What pressing passes for the first time, over the button.
        if let Some(price) = &estimate {
            for crossing in crossing_notes(price.crossings.clone(), cx) {
                notice = notice.body(crossing);
            }
        }
        if busy {
            return notice;
        }
        notice.action(
            Action::on(
                SharedString::from(format!("redraw-{}-scenes", outdated.id)),
                tr(bardo, outdated.redraw),
                kit::Rank::Secondary,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_scene(action, BudgetConsent::Ask, window, cx)
                }),
            )
            .price(including(
                bardo,
                estimate,
                view.reviews.follows,
                Text::PictureReviewIncluded,
            ))
            .disabled(held),
        )
    }

    /// What the Scenes and Clips stages warn of, for the attention line
    /// (#899): the jobs at work or stopped, and the scenes out of date,
    /// worth a look or with a serious note.
    fn scenes_warnings(
        &self,
        stage: Stage,
        view: &ScenesView,
        cx: &mut Context<Self>,
    ) -> Vec<Notice> {
        let scenes = stage == Stage::Scenes;
        // The plan is every scene's: a run ahead made it, on the stage that
        // shows it whole.
        let plan_unseen = scenes
            .then(|| {
                self.run_ahead
                    .update(cx, |panel, cx| panel.unseen_as_notice(UnseenKind::Plan, cx))
            })
            .flatten();
        let mut notices: Vec<Notice> = view
            .job
            .as_ref()
            .and_then(|job| self.scenes_job(job, cx))
            .into_iter()
            .collect();
        if scenes {
            notices.extend(self.custom_jobs(cx));
            notices.extend(self.three_d_jobs(cx));
        }
        let bardo = self.bardo.read(cx);
        // A cancelled job reads cancelled at once, and the stage stays busy
        // until its handler lets go of what it had sent: say why.
        if view.stopping {
            notices.push(
                Notice::brief(
                    "scenes-stopping",
                    Tone::Info,
                    tr(bardo, Text::ScenesStopping),
                )
                .working(),
            );
        }
        notices.extend(plan_unseen);
        notices.extend(self.placed_scenes(view, cx));
        if view.can_fit {
            notices.push(
                Notice::brief("fit-scenes", Tone::Info, tr(bardo, Text::FitScenesTitle)).body(
                    guide::note(
                        bardo,
                        "fit-scenes-more",
                        tr(bardo, Text::FitScenesHint),
                        guide::refs::SCENES_FIT,
                        cx,
                    ),
                ),
            );
        }
        notices.extend(self.restyled(view, cx));
        // Said where clips are bought too: a clip of an image that shows
        // an older face costs more than the image.
        notices.extend(self.old_portraits(view, cx));
        // A clip starts from its picture: the ones with a serious note open
        // are named before animating them (#791), and the prompts with one
        // before drawing from them (#793).
        let serious = match stage {
            Stage::Clips if !view.is_busy() => self
                .serious_before_clips(cx)
                .map(|said| (Text::AttentionSeriousToAnimate, said)),
            Stage::Scenes if !view.is_busy() => self
                .serious_before_drawing(cx)
                .map(|said| (Text::AttentionSeriousToDraw, said)),
            _ => None,
        };
        if let Some((short, (n, said))) = serious {
            notices.push(Notice::new(
                "serious-notes",
                Tone::Warning,
                bardo.text_with(short, &[("n", &n.to_string())]),
                said,
            ));
        }
        // Who appears changed after the plan: the video's settings hold it.
        if scenes && self.who_appears.read(cx).changed_after_plan() {
            notices.push(
                Notice::new(
                    "who-changed",
                    Tone::Warning,
                    tr(bardo, Text::AttentionWhoChanged),
                    tr(bardo, Text::WhoAppearsChanged),
                )
                .action(Action::on(
                    "who-changed-open",
                    tr(bardo, Text::WhoAppearsOpen),
                    kit::Rank::Quiet,
                    cx.listener(|this, _: &ClickEvent, window, cx| this.open_settings(window, cx)),
                )),
            );
        }
        // The channel's model was retired by its provider: say which one
        // makes the clips now.
        if stage == Stage::Clips
            && let Some(old) = view.clips.default_replaces.as_ref()
            && let Some(new) = view.clips.default_model.as_ref()
        {
            let new = new.name.to_string();
            notices.push(Notice::new(
                "clips-model-replaced",
                Tone::Info,
                bardo.text_with(Text::AttentionModelReplaced, &[("new", &new)]),
                bardo.text_with(
                    Text::ClipsChannelModelReplaced,
                    &[("old", old), ("new", &new)],
                ),
            ));
        }
        notices
    }

    /// What stands over the scenes: an error, what writing the custom ones
    /// costs, why nothing can be planned yet, and the questions before
    /// discarding images or going past a budget.
    fn scenes_notices(
        &self,
        stage: Stage,
        view: &ScenesView,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let lost = view
            .plan
            .as_ref()
            .map_or_else(bardo_app::ReplanLoss::default, bardo_app::ReplanLoss::of);
        let confirm = self.confirm_replan.then(|| {
            kit::card(cx)
                .p_3()
                .gap_2()
                .border_color(theme.warning)
                .child(
                    div()
                        .text_body()
                        .child(SharedString::from(lost.question(bardo))),
                )
                .child(
                    kit::buttons().child(
                        kit::paid(
                            "confirm-replan-scenes",
                            tr(bardo, lost.confirm()),
                            kit::Rank::Danger,
                            including(
                                bardo,
                                view.plan_estimate
                                    .as_ref()
                                    .and_then(|estimate| usual_price(bardo, estimate)),
                                view.plan_reviews.follows,
                                Text::PlanReviewIncluded,
                            ),
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.run_scene(
                                SceneAction::Plan {
                                    discard_images: true,
                                },
                                BudgetConsent::Ask,
                                window,
                                cx,
                            )
                        }))
                        .beside(
                            kit::button(
                                "cancel-replan-scenes",
                                tr(bardo, Text::CancelReplanScenes),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.confirm_replan = false;
                                    cx.notify();
                                },
                            )),
                        ),
                    ),
                )
                .into_any_element()
        });
        let ask = self.budget_ask(cx).map(|(action, estimate)| {
            let action = *action;
            let paid = |one: Text, many: Text, paid: usize| match paid {
                1 => tr(bardo, one),
                _ => bardo.text_with(many, &[("paid", &paid.to_string())]).into(),
            };
            // Which choice about clips paid for this is the price of.
            let choice = match action {
                SceneAction::AnimateNew(_, n) => {
                    Some(paid(Text::ClipsPaidAgainOne, Text::ClipsPaidAgainMany, n))
                }
                SceneAction::AnimatePaid(_, n) => {
                    Some(paid(Text::ClipsPaidRestOne, Text::ClipsPaidRestMany, n))
                }
                _ => None,
            };
            budget_question_about(
                "scenes-budget",
                About {
                    step: self.step_name(action, cx).map(SharedString::from),
                    choice,
                },
                bardo,
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_scene(action, BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.scenes_ask = None;
                    cx.notify();
                }),
            )
        });
        // Before the first plan the empty stage says it, with the way there.
        let no_narration = (view.narration.is_none() && view.plan.is_some()).then(|| {
            kit::notice(Tone::Info, tr(bardo, Text::ScenesNoNarration), cx).into_any_element()
        });
        // Where the plan is asked for: the clips of a plan already made
        // do not wait for another.
        let too_long = (view.too_long && stage == Stage::Scenes).then(|| {
            kit::notice(Tone::Warning, tr(bardo, Text::ScenesNarrationTooLong), cx)
                .into_any_element()
        });

        self.scenes_error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element())
            .into_iter()
            .chain(no_narration)
            .chain(too_long)
            .chain(confirm)
            .chain(ask)
            .collect()
    }

    /// What a question about `action` asks for: the words of its button,
    /// after its scene when it is of one, or fuller ones where the button's
    /// say too little alone. The question stands over the list
    /// while another scene is picked.
    pub(super) fn step_name(&self, action: SceneAction, cx: &App) -> Option<String> {
        let bardo = self.bardo.read(cx);
        let view = self.scenes.as_ref()?;
        let plan = view.plan.as_ref();
        let say = |text: Text| bardo.text(text).into_owned();
        let many = |text: Text, n: usize| bardo.text_with(text, &[("n", &n.to_string())]);
        let of = |index: usize, step: String| {
            format!("{} · {step}", many(Text::UnsavedSceneName, index + 1))
        };
        let member = |member: usize| plan?.cast_member(member).ok();
        let clips = |asked: ClipsAsked| match asked {
            ClipsAsked::Missing => many(
                match view.clips.mode.animated() {
                    AnimatedScenes::Hook => Text::AnimateHookClips,
                    AnimatedScenes::None | AnimatedScenes::All => Text::AnimateMissingClips,
                },
                view.clips.missing.len(),
            ),
            ClipsAsked::Scene(index) => {
                let has_clip = plan
                    .and_then(|plan| plan.scene(index).ok())
                    .is_some_and(|scene| scene.clip().is_some());
                let step = (view.clips.scenes.get(index)).map(|view| view.step);
                of(
                    index,
                    say(match step {
                        Some(ClipStep::Draft) => Text::AnimateSceneDraft,
                        _ if has_clip => Text::AnimateSceneAgain,
                        _ => Text::AnimateScene,
                    }),
                )
            }
            ClipsAsked::SceneFull(index) => of(index, say(Text::AnimateSceneFull)),
        };
        Some(match action {
            SceneAction::Plan { .. } => say(match plan {
                Some(_) => Text::ReplanScenes,
                None => Text::PlanScenes,
            }),
            SceneAction::DrawMissing => {
                let missing = plan.map_or(0, |plan| plan.missing_images().len());
                many(
                    Text::counted(
                        missing,
                        Text::GenerateSceneImagesOne,
                        Text::GenerateSceneImages,
                    ),
                    missing,
                )
            }
            // Free: it never asks.
            SceneAction::ComposeMissing => return None,
            SceneAction::DrawBackdrop => say(Text::DrawShotBackdrop),
            SceneAction::Redraw(index) => of(index, say(Text::RegenerateSceneImage)),
            SceneAction::RedrawPortrait(index) => {
                let cast = member(index)?;
                let redraw = MemberTexts::of(cast.kind()).redraw;
                format!("{} · {}", cast.name, say(redraw))
            }
            SceneAction::DrawSheet(index) => {
                let cast = member(index)?;
                let sheet = match cast.sheet() {
                    Some(_) => Text::CastSheetRedraw,
                    None => Text::CastSheetDraw,
                };
                format!("{} · {}", cast.name, say(sheet))
            }
            SceneAction::RedrawRestyled => format!(
                "{} · {}",
                many(Text::ScenesRestyled, view.restyled.len()),
                say(Text::RedrawRestyled)
            ),
            SceneAction::RedrawOldPortraits => format!(
                "{} · {}",
                many(Text::ScenesOldPortraits, view.old_portraits.len()),
                say(Text::RedrawOldPortraits)
            ),
            SceneAction::AnimateMissing => clips(ClipsAsked::Missing),
            SceneAction::Animate(index) => clips(ClipsAsked::Scene(index)),
            SceneAction::AnimateFull(index) => clips(ClipsAsked::SceneFull(index)),
            SceneAction::AnimateNew(asked, _) | SceneAction::AnimatePaid(asked, _) => clips(asked),
            SceneAction::Finish(index) => of(index, say(Text::MakeFinal)),
            SceneAction::FixShot(index, shot) => of(
                index,
                format!("{} ({})", say(Text::MotionGuideFixShot), shot + 1),
            ),
            SceneAction::WriteCustom(kind) => many(
                match kind {
                    CodeKind::Page => Text::CustomWriteAll,
                    CodeKind::Script => Text::ThreeDWriteAll,
                },
                Writings::of(view, kind).to_write.len(),
            ),
            SceneAction::CustomWrite(kind, index) => {
                let started = plan
                    .and_then(|plan| kind.record(plan.scene(index).ok()?))
                    .is_some_and(super::custom_scenes::is_started);
                of(
                    index,
                    say(match started {
                        true => Text::CustomFromScratch,
                        false => Text::CustomWrite,
                    }),
                )
            }
            SceneAction::CustomGoOn(_, index) => of(index, say(Text::CustomGoOnStep)),
            SceneAction::CustomChange(_, index, _) => of(index, say(Text::CustomChangeSend)),
        })
    }

    /// The question before animating scenes with a clip paid for already
    /// (#297): fetching it leads, a new one says its price.
    pub(super) fn paid_clips_question(&self, cx: &Context<Self>) -> Option<AnyElement> {
        // It waits, like the button that asked, for the texts it goes by.
        let (_, clips) = (self.clips_paid_ask.as_ref())
            .filter(|(action, _)| self.waits_for_text(*action, cx).is_none())?;
        let bardo = self.bardo.read(cx);
        let (fetch, anew) = bardo.clips_paid_choices(clips);
        let rest = (clips.rest.as_ref()).and_then(|rest| usual_price(bardo, rest));
        let whole = usual_price(bardo, &clips.anew);
        let why = match clips.paid.len() {
            1 => Text::ClipsPaidIt,
            _ => Text::ClipsPaidThem,
        };
        let card = kit::card(cx)
            .p_3()
            .gap_2()
            .child(
                kit::notice(
                    Tone::Info,
                    SharedString::from(bardo.clips_paid_title(clips)),
                    cx,
                )
                .font_semibold(),
            )
            .child(div().text_body().child(tr(bardo, why)))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        kit::paid("clips-paid-fetch", fetch, kit::Lead::Decision, rest).on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.answer_paid_clips(false, window, cx);
                            }),
                        ),
                    )
                    .child(
                        kit::paid("clips-paid-anew", anew, kit::Rank::Quiet, whole)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.answer_paid_clips(true, window, cx);
                            }))
                            .beside(
                                kit::button(
                                    "clips-paid-cancel",
                                    tr(bardo, Text::ClipsPaidCancel),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.clips_paid_ask = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            );
        Some(card.into_any_element())
    }

    /// The scenes, every one or only those with something left: their
    /// picture, time and narration, prompt, image and clip states, clip
    /// model and price; ↑/↓ and Enter over them.
    fn scene_grid(
        &self,
        stage: Stage,
        view: &ScenesView,
        states: &[SceneState],
        selected: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Collection {
        let keys = self.scene_keys(stage, selected.map(|index| states[index]), cx);
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let mut collection = Collection::new(CollectionKind::Grid, "scene-grid");
        // The slots take the video's shape.
        let upright = self.frame(false, cx).upright;
        let corner = match crate::layout::scenes_form(cx) {
            ScenesForm::Table | ScenesForm::Reading => t.radius,
            ScenesForm::Gallery => t.radius_lg,
        };
        collection.upright = upright;
        collection.asked = self.asks_over_scenes(cx);
        let floating = self.scene_chat.open_index().is_some() && self.chat_floats(cx);
        let scenes = view.plan.as_ref().map_or(&[][..], |plan| plan.scenes());
        // What a scene has, shown by its icon; what it lacks is its chip's
        // to say, so no mark tells by color alone.
        let mark = |icon: Lucide, present: bool| {
            present.then(|| {
                Icon::new(icon)
                    .size(kit::scaled_px(14.))
                    .text_color(t.text2)
                    .into_any_element()
            })
        };
        let image_states = scene_states(view, Stage::Scenes);
        let clip_states = scene_states(view, Stage::Clips);
        // What a run ahead made of a scene on this stage that nobody looked
        // at yet.
        let unseen: HashSet<usize> = self
            .run_ahead
            .read(cx)
            .unseen()
            .at(stage)
            .filter_map(|item| item.scene)
            .collect();
        collection.headings = Headings {
            picture: Some(tr(bardo, Text::SceneColumnPicture)),
            time: Some(tr(bardo, Text::SceneColumnTime)),
            text: Some(tr(bardo, Text::SceneColumnNarration)),
            state: Some(tr(bardo, Text::SceneColumnState)),
        };
        collection.keys = Some(keys);
        let custom_states: Vec<Option<State>> = (0..scenes.len())
            .map(|index| {
                (self.three_d_state_said(index, cx)).or_else(|| self.custom_state_said(index, cx))
            })
            .collect();
        collection.tiles = scenes
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.pending_only || states[*index].is_pending())
            .map(|(index, scene)| {
                let state = states[index];
                let clip = view.clips.scenes.get(index);
                let plain = |text: SharedString| div().truncate().child(text).into_any_element();
                let dash = || plain(SharedString::from("—"));
                let mut tile = Tile::new(
                    ("scene-card", index),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.selected_scene = Some(index);
                        this.follow_scene_chat(index, cx);
                        this.show_scene_details(cx);
                        cx.notify();
                    })),
                );
                tile.selected = selected == Some(index);
                let fit = picture_fit(scene);
                tile.picture = self.standing_picture(scene, cx).map(|path| {
                    // The picture takes its slot's corners, unless it was
                    // composed in the other shape and leaves them empty.
                    let fills = (scene.composed_clip().filter(|_| scene.is_composed_scene()))
                        .is_none_or(|clip| (clip.aspect == AspectRatio::Vertical) == upright);
                    framed(path, fit, upright)
                        .when(fills, |picture| picture.rounded(corner))
                        .into_any_element()
                });
                // The floating chat sits beside the picked scene's picture.
                if tile.selected && floating {
                    let recorder = self.scene_chat.picked_recorder();
                    tile.picture = tile.picture.take().map(|picture| {
                        div()
                            .relative()
                            .size_full()
                            .child(picture)
                            .child(scene_chat::record_bounds(recorder))
                            .into_any_element()
                    });
                }
                tile.number = Some(SharedString::from((index + 1).to_string()));
                tile.time = Some(SharedString::from(format!(
                    "{}–{}",
                    clock(scene.start),
                    clock(scene.end)
                )));
                tile.text = Some(SharedString::from(scene.text.clone()));
                // A scene with nothing left to do may still show an older
                // face, or be found media shown as it is (#444): said as
                // its state.
                // What is said of the prompt and of the picture drawn from
                // it is one count.
                let noted = view.reviews.to_look_at(index) + view.plan_reviews.to_look_at(index);
                let serious = view.reviews.serious_to_look_at(index)
                    + view.plan_reviews.serious_to_look_at(index);
                let clip_noted = view.clip_reviews.to_look_at(index);
                let clip_serious = view.clip_reviews.serious_to_look_at(index);
                // On its own stage each says how many.
                let (here, here_serious) = match stage {
                    Stage::Clips => (clip_noted, clip_serious),
                    _ => (noted, serious),
                };
                if here > 0 {
                    tile.noted = Some(notes_said(bardo, here, here_serious));
                }
                // One that waits for the user still says so: the notes
                // stand beside that, never in its place.
                let state_said = if let Some(custom) = custom_states[index].clone() {
                    // Each state a custom scene can be in has its name, and
                    // so has what one left on a scene that is another kind:
                    // the notes have a line of their own.
                    Some(custom)
                } else if here > 0 && state == SceneState::Done {
                    Some(to_look_at(bardo, here_serious > 0))
                } else {
                    scene_state(bardo, state, composes(scene))
                };
                tile.state = Some(state_said.unwrap_or_else(|| {
                    if view.old_portraits.contains(&index) {
                        State::toned(Tone::Warning, tr(bardo, Text::SceneCardOldPortrait))
                    } else if scene.is_found() {
                        // Not something left to do, but what the scene is: the
                        // gallery says it too.
                        State::to_do(tr(bardo, Text::SceneCardFound))
                    } else {
                        State::quiet(tr(bardo, Text::SceneStateDone))
                    }
                }));
                tile.unseen = unseen
                    .contains(&index)
                    .then(|| tr(bardo, Text::UnseenLabel));
                // The eye stands for the stage's own mark: it says there is
                // one, and a gallery's caption has little room.
                let marked = |of: Stage| !(tile.unseen.is_some() && stage == of);
                tile.marks = mark(
                    Lucide::Image,
                    marked(Stage::Scenes) && (scene.picture().is_some() || scene.is_found()),
                )
                .into_iter()
                .chain(mark(
                    Lucide::Film,
                    marked(Stage::Clips) && scene.clip().is_some() && !scene.is_undrawn(),
                ))
                .collect();
                tile.attention = state == SceneState::Review;
                tile.failed = state == SceneState::Failed;
                // A composed scene draws nothing: the prompt it kept from
                // before is not what it shows.
                tile.detail = match composed_scenes::composed_detail(bardo, scene) {
                    // A composed scene (#473): its design.
                    Some(detail) => Some(detail),
                    // A custom one: what it must show.
                    None if scene.is_custom_scene() => scene
                        .custom_scene()
                        .map(|custom| SharedString::from(custom.subject().to_owned())),
                    None if scene.is_three_d_scene() => {
                        super::three_d_scenes::three_d_detail(bardo, scene)
                    }
                    None => (!scene.is_undrawn())
                        .then(|| SharedString::from(scene.prompt().as_str().to_owned())),
                };
                tile.facts = vec![
                    Column {
                        label: tr(bardo, Text::SceneColumnImage),
                        // The table's image column says it at any stage.
                        value: match image_states[index] {
                            _ if let Some(custom) = &custom_states[index] => {
                                kit::state(custom, cx).into_any_element()
                            }
                            SceneState::Done if noted > 0 => {
                                kit::state(&to_look_at(bardo, serious > 0), cx).into_any_element()
                            }
                            SceneState::Done if view.old_portraits.contains(&index) => kit::state(
                                &State::toned(Tone::Warning, tr(bardo, Text::SceneCardOldPortrait)),
                                cx,
                            )
                            .into_any_element(),
                            image_state => state_word(bardo, image_state, composes(scene), cx),
                        },
                        numeric: false,
                    },
                    Column {
                        label: tr(bardo, Text::SceneColumnClip),
                        value: match clip_states[index] {
                            // A composed or found picture is never animated.
                            _ if scene.is_undrawn() => dash(),
                            // Nothing to animate yet: the image column says why.
                            SceneState::ToDraw => dash(),
                            SceneState::Done if clip_noted > 0 => {
                                kit::state(&to_look_at(bardo, clip_serious > 0), cx)
                                    .into_any_element()
                            }
                            clip_state => state_word(bardo, clip_state, false, cx),
                        },
                        numeric: false,
                    },
                    Column {
                        label: tr(bardo, Text::SceneColumnModel),
                        value: clip
                            .filter(|_| !scene.is_undrawn())
                            .and_then(|clip| clip.model.as_ref())
                            .map_or_else(dash, |model| {
                                plain(SharedString::from(model.name.to_string()))
                            }),
                        numeric: false,
                    },
                    Column {
                        label: tr(bardo, Text::SceneColumnCost),
                        value: clip
                            .filter(|_| !scene.is_undrawn())
                            .and_then(|clip| Some((clip.price?, clip.price_up_to)))
                            .map_or_else(dash, |(price, up_to)| {
                                let price = bardo.money(price);
                                plain(SharedString::from(match up_to {
                                    true => bardo
                                        .text_with(Text::SceneClipPriceUpTo, &[("price", &price)]),
                                    false => price,
                                }))
                            }),
                        numeric: true,
                    },
                ];
                tile
            })
            .collect();
        // Without a plan the caller says what makes one.
        if collection.tiles.is_empty() && !scenes.is_empty() {
            let empty = EmptyState::new(Lucide::ListChecks, tr(bardo, Text::FilterPendingEmpty))
                .why(tr(bardo, Text::FilterPendingEmptyWhy))
                .action(Action::on(
                    "scenes-show-all",
                    tr(bardo, Text::FilterPendingShowAll),
                    kit::Rank::Secondary,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.pending_only = false;
                        cx.notify();
                    }),
                ));
            collection.empty = Some(empties::page(empty, cx));
        }
        collection
    }

    /// What the stage says before the first scene (#869): the action that
    /// plans them, or the stage that comes first.
    fn no_scenes(
        &self,
        stage: Stage,
        view: &ScenesView,
        plan: Option<Action>,
        info: Option<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let empty = EmptyState::new(
            if stage == Stage::Clips {
                Lucide::Film
            } else {
                Lucide::Image
            },
            tr(bardo, Text::ScenesEmpty),
        );
        let empty = if view.narration.is_none() {
            empty
                .why(tr(bardo, Text::ScenesEmptyNarration))
                .action(empties::open(
                    bardo,
                    Text::ScenesOpenNarration,
                    GuidePlace::Stage(Stage::Narration),
                ))
        } else if view.is_busy() {
            empty.why(tr(bardo, Text::ScenesEmptyRunning))
        } else if stage == Stage::Clips {
            empty
                .why(tr(bardo, Text::ScenesEmptyClips))
                .action(empties::open(
                    bardo,
                    Text::ScenesOpenScenes,
                    GuidePlace::Stage(Stage::Scenes),
                ))
        } else {
            let empty = empty.why(tr(bardo, Text::ScenesEmptyWhy));
            match plan {
                Some(plan) => empty.action(plan),
                None => empty,
            }
        };
        empties::page(empty.controls(info), cx)
    }

    /// ↑/↓ walk the scenes; Enter accepts what the selected one waits on.
    fn scene_keys(
        &self,
        stage: Stage,
        selected: Option<SceneState>,
        cx: &mut Context<Self>,
    ) -> CollectionKeys {
        let screen = cx.entity().downgrade();
        let on_step = Rc::new(move |step: Step, _: &mut Window, cx: &mut App| {
            let _ = screen.update(cx, |this, cx| this.step_scene(stage, step, cx));
        });
        let screen = cx.entity().downgrade();
        let on_enter = (selected == Some(SceneState::Review)).then(|| {
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = screen.update(cx, |this, cx| this.accept_shown(stage, window, cx));
            }) as crate::parts::OnKey
        });
        CollectionKeys {
            focus: self.scene_keys.clone(),
            on_step,
            on_enter,
            hint: Some(guide::keys_hint(
                self.bardo.read(cx),
                Text::SceneKeysHint,
                guide::refs::SHORTCUTS_LISTS,
            )),
            scroll: Some(self.scene_scroll.clone()),
            ringed: None,
            across: false,
            on_space: None,
        }
    }

    /// The frame a scene's picture is shown in, in the video's shape.
    pub(super) fn frame(&self, paired: bool, cx: &App) -> Frame {
        let upright = self
            .scenes
            .as_ref()
            .and_then(|view| self.bardo.read(cx).video_format(&view.project).ok())
            .is_some_and(|format| format.aspect() == AspectRatio::Vertical);
        Frame {
            paired,
            ..Frame::alone(upright)
        }
    }

    /// The picked scene, in sections under its heading: its picture (the
    /// current one beside a new one to review, with the decision), its
    /// narration, then what the stage holds of it: the prompt, the place
    /// and who it shows (Scenes) or how it moves and its clip (Clips),
    /// what the other stage has of it as a fact, and *Adjust with AI*;
    /// provenance folded behind "Generation details".
    fn scene_inspector(&self, stage: Stage, index: usize, cx: &mut Context<Self>) -> Inspector {
        let Some(view) = self.scenes.as_ref() else {
            return Inspector::new(Vec::new());
        };
        let Some(scene) = view.plan.as_ref().and_then(|plan| plan.scenes().get(index)) else {
            return Inspector::new(Vec::new());
        };
        let open = self
            .editing_scene
            .filter(|(_, editing, _)| *editing == index)
            .map(|(_, _, field)| field)
            // One open on the other stage holds nothing back here.
            .filter(|field| super::unsaved::scene_stage(*field) == stage);
        let busy = view.is_busy();
        // What leads (the picture and its decision) and what follows the
        // narration.
        let (lead, rest): (Vec<InspectorSection>, Vec<InspectorSection>) = if stage == Stage::Clips
        {
            // How the clip moves is the tall part: where there are two
            // columns it has one of its own.
            let (lead, rest) = self.scene_clip_sections(index, scene, open, cx);
            (
                lead,
                rest.into_iter().map(InspectorSection::second).collect(),
            )
        } else {
            let (mut lead, rest) = self.scene_image_sections(index, scene, open, busy, cx);
            // What a custom page left on a scene that is another kind now
            // comes first: it was paid for, and it waits.
            let mut aside =
                self.custom_aside_sections(index, scene, busy || view.is_animating(), cx);
            if let (Some(first), Some(after)) = (aside.first_mut(), lead.first_mut()) {
                first.ruled = false;
                after.ruled = true;
            }
            aside.append(&mut lead);
            (aside, rest)
        };
        // What the other stage has of the scene, as a fact with the way
        // there.
        let other = self.other_stage_section(stage, index, scene, cx);
        // The scene's chat, on its image or its clip (#369).
        let chat = if stage == Stage::Clips {
            self.render_scene_chat(
                index,
                ChatTarget::Clip,
                // A guide alone opens it too: the chat changes it (#645).
                (scene.clip().is_some() || scene.motion_guide().is_some()) && !scene.is_undrawn(),
                open.is_some(),
                cx,
            )
        } else if scene.is_undrawn()
            || self.composed_form_open(index)
            || self.custom_form_open(index)
        {
            // Nothing of it is drawn: there is no image to adjust.
            None
        } else {
            self.render_scene_chat(
                index,
                ChatTarget::Image,
                scene.image().is_some(),
                open.is_some(),
                cx,
            )
        };
        let unseen = self.run_ahead.update(cx, |panel, cx| {
            let kind = match stage {
                Stage::Clips => UnseenKind::Clip,
                _ if scene.is_three_d_scene() => UnseenKind::ThreeDScene,
                _ => UnseenKind::Picture,
            };
            panel.scene_unseen_mark(kind, index, cx)
        });
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;

        let heading = InspectorHeading {
            title: SharedString::from(
                bardo.text_with(Text::SceneHeading, &[("n", &(index + 1).to_string())]),
            ),
            figure: Some(SharedString::from(format!(
                "{}–{}",
                clock(scene.start),
                clock(scene.end)
            ))),
            marks: scene
                .is_edited()
                .then(|| kit::chip(Tone::Info, tr(bardo, Text::SceneEdited), cx).into_any_element())
                .into_iter()
                .chain(unseen)
                .collect(),
        };
        let narration = InspectorSection::new(tr(bardo, Text::NarrationTitle))
            .body(
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(SharedString::from(scene.text.clone())),
            )
            .ruled();

        // Provenance: the image and the clip. A composed picture came from
        // no model, whatever drawing or clip the scene kept from before.
        let models = &view.clips.models;
        let lines: Vec<SharedString> = scene
            .image()
            .filter(|_| !scene.is_undrawn())
            .map(|image| {
                let generation = &image.generation;
                let usage = generation.usage;
                SharedString::from(bardo.text_with(
                    Text::SceneImageRecord,
                    &[
                        ("model", &generation.model),
                        (
                            "tokens",
                            &(usage.input_tokens + usage.output_tokens).to_string(),
                        ),
                        ("n", &generation.template.number.to_string()),
                    ],
                ))
            })
            .into_iter()
            .chain(
                scene
                    .clip()
                    .filter(|_| !scene.is_undrawn())
                    .map(|clip| clip_record(bardo, models, clip)),
            )
            .collect();
        let footer = (!lines.is_empty()).then(|| {
            kit::details(
                ("scene-details", index),
                tr(bardo, Text::GenerationDetails),
                lines,
            )
            .into_any_element()
        });

        // The chat follows what it changes.
        let chat = chat.map(|chat| {
            let chat = InspectorSection::of([chat]).ruled();
            if rest.iter().any(|section| section.second) {
                chat.second()
            } else {
                chat
            }
        });
        let sections = lead
            .into_iter()
            .chain(Some(narration))
            .chain(rest)
            .chain(other)
            .chain(chat)
            .collect();
        let mut inspector = Inspector::of_sections(heading, sections);
        inspector.footer = footer;
        inspector.scroll = Some(self.inspector_scroll.clone());
        inspector.opened_by(tr(self.bardo.read(cx), Text::InspectorScene))
    }

    /// What the other stage has of the scene, as a fact, with the quiet
    /// action that shows the scene there: its clip on Scenes, its image
    /// on Clips. `None` for a scene the other stage does nothing to.
    fn other_stage_section(
        &self,
        stage: Stage,
        index: usize,
        scene: &Scene,
        cx: &mut Context<Self>,
    ) -> Option<InspectorSection> {
        let view = self.scenes.as_ref()?;
        let (other, label, open) = if stage == Stage::Clips {
            (
                Stage::Scenes,
                Text::SceneColumnImage,
                Text::SceneOpenInScenes,
            )
        } else {
            (Stage::Clips, Text::SceneColumnClip, Text::SceneOpenInClips)
        };
        // A composed or found picture is never animated.
        if other == Stage::Clips && !scene.can_animate() {
            return None;
        }
        let state = *scene_states(view, other).get(index)?;
        // A scene with no picture yet has nothing on Clips to open.
        if other == Stage::Clips && state == SceneState::ToDraw {
            return None;
        }
        let bardo = self.bardo.read(cx);
        // A custom scene has no image: it is the scene that is to write.
        let label = match scene.kind() {
            SceneKind::Custom => Text::CustomTitle,
            SceneKind::ThreeD => Text::ThreeDTitle,
            _ => label,
        };
        let state = (stage == Stage::Clips)
            .then(|| {
                (self.three_d_state_said(index, cx)).or_else(|| self.custom_state_said(index, cx))
            })
            .flatten()
            .or_else(|| scene_state(bardo, state, composes(scene)))
            .unwrap_or_else(|| State::quiet(tr(bardo, Text::SceneStateDone)));
        Some(
            InspectorSection::new(tr(bardo, label))
                .beside(kit::state(&state, cx))
                .action(
                    kit::button(
                        ("scene-other-stage", index),
                        tr(bardo, open),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            // The scene stays picked on the other stage.
                            this.selected_scene = Some(index);
                            this.pick_stage(other, cx);
                            cx.notify();
                        },
                    )),
                )
                .ruled(),
        )
    }

    /// The Clips stage of the inspector: the picture the clip starts
    /// from, a new clip to review and what the check noted, then how it
    /// moves, its model and price, and the clip in use.
    fn scene_clip_sections(
        &self,
        index: usize,
        scene: &Scene,
        open: Option<SceneText>,
        cx: &mut Context<Self>,
    ) -> (Vec<InspectorSection>, Vec<InspectorSection>) {
        let Some(view) = self.scenes.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let clip = view
            .clips
            .scenes
            .get(index)
            .filter(|_| scene.can_animate())
            .map(|clip| self.render_scene_clip(index, scene, clip, open, cx));
        let bardo = self.bardo.read(cx);
        // A composed picture is never animated: said instead of
        // asking for an image it does not wait for. Nor is found media.
        let no_clip = if scene.is_found() {
            Text::SceneClipFound
        } else if (scene.custom_scene())
            .is_some_and(|custom| scene.is_custom_scene() && custom.in_use().is_none())
        {
            Text::CustomNotWritten
        } else if scene.is_custom_scene() {
            Text::CustomNeverAnimated
        } else if scene.is_three_d_scene() {
            Text::ThreeDNeverAnimated
        } else if scene.is_composed_scene() {
            Text::ComposedNeverAnimated
        } else if scene.shows_composed_shot() {
            Text::SceneClipComposed
        } else {
            Text::SceneNoImage
        };
        let picture = shown_picture(
            bardo,
            scene,
            self.standing_picture(scene, cx),
            self.frame(false, cx),
            cx,
        );
        let clip = clip.unwrap_or_else(|| muted(cx, tr(bardo, no_clip)));
        let waiting = scene
            .can_animate()
            .then(|| self.render_pending_clip(index, scene, cx))
            .flatten()
            .map(|waiting| InspectorSection::of([waiting]));
        let notes = self.made_note_sections(Made::Clips, index, cx);
        let picture = InspectorSection::of([picture]);
        // Where the scenes are read the picture is as wide as the page: a
        // decision under it would open out of sight (#968).
        let over = crate::layout::scenes_form(cx) == ScenesForm::Reading;
        let (first, second) = match waiting {
            Some(waiting) if over => (waiting, Some(picture)),
            waiting => (picture, waiting),
        };
        (
            [first].into_iter().chain(second).chain(notes).collect(),
            vec![InspectorSection::of([clip]).ruled()],
        )
    }

    /// The Scenes stage of the inspector. What leads: why the image
    /// failed, and the image, or the current one beside a new one to
    /// review with *Use new* and *Keep current*. What follows the
    /// narration: the prompt with drawing again, what the scene shows,
    /// its place and who appears in it.
    fn scene_image_sections(
        &self,
        index: usize,
        scene: &Scene,
        open: Option<SceneText>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<InspectorSection>, Vec<InspectorSection>) {
        let kind = self.render_scene_kind(index, scene, busy, open.is_some(), cx);
        // A new form opened over a product shot shows in its place.
        if scene.shows_composed_shot() && !self.composed_form_open(index) {
            return self.composed_scene_sections(index, scene, kind, busy, cx);
        }
        // What it shows (#444): found media take the drawing's place.
        let found = self.render_scene_found(index, scene, busy, cx);
        // A composed scene (#473), or one whose new form is open, shows
        // its form instead.
        // A custom scene (#742), or one *Custom* was just picked for, is a
        // clip of its own page: no prompt of a picture model's.
        if self.shows_custom(index, scene) {
            let locked = busy || (self.scenes.as_ref()).is_some_and(|view| view.is_animating());
            return self.custom_sections(index, scene, found.or(kind), locked, cx);
        }
        if scene.is_composed_scene() || self.composed_form_open(index) {
            return self.composed_form_sections(index, scene, found.or(kind), busy, cx);
        }
        // A 3D scene (#735) is a clip this computer draws.
        if scene.is_three_d_scene() {
            let locked = busy || (self.scenes.as_ref()).is_some_and(|view| view.is_animating());
            return self.three_d_sections(index, scene, found.or(kind), locked, cx);
        }
        if scene.is_found() {
            let bardo = self.bardo.read(cx);
            let picture = self.standing_picture(scene, cx);
            let picture = shown_picture(bardo, scene, picture, self.frame(false, cx), cx);
            return (
                vec![InspectorSection::of([picture])],
                found
                    .map(|found| InspectorSection::of([found]).ruled())
                    .into_iter()
                    .collect(),
            );
        }
        let editor = (open == Some(SceneText::Image)).then(|| {
            let name = tr(self.bardo.read(cx), Text::SceneImagePrompt);
            self.render_prompt_editor(index, name, None, cx)
        });
        let held = self.held_for(SceneAction::Redraw(index), cx);
        let bardo = self.bardo.read(cx);
        let checked = self
            .scenes
            .as_ref()
            .is_some_and(|view| view.reviews.follows);
        let redraw_price = self
            .scenes
            .as_ref()
            .and_then(|view| view.image_estimates.get(index))
            .and_then(|estimate| usual_price(bardo, estimate));

        let failure = scene.failure().map(|kind| {
            InspectorSection::of([kit::notice(
                Tone::Danger,
                format!(
                    "{} {}",
                    bardo.text(Text::SceneFailed),
                    bardo.text(self.scene_failure(index, kind))
                ),
                cx,
            )
            .into_any_element()])
        });

        let media = match scene.pending() {
            None => InspectorSection::of([scene_picture(
                bardo,
                scene.image(),
                self.frame(false, cx),
                cx,
            )]),
            // The new image to review is where drawing again leads: the
            // two side by side, each under its label, then the decision.
            Some(pending) => {
                let pictured = |label: Text, image: Option<&SceneImage>| {
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(field_label(tr(bardo, label)))
                        .child(scene_picture(bardo, image, self.frame(true, cx), cx))
                };
                InspectorSection::new(tr(bardo, Text::ScenePendingTitle))
                    .beside(guide::info(
                        bardo,
                        ("pending-image-info", index),
                        tr(bardo, Text::ScenePendingHint),
                        guide::refs::SCENES_REDRAW,
                    ))
                    .body(
                        h_flex()
                            .gap_2()
                            .items_start()
                            .child(pictured(Text::SceneCurrentImage, scene.image()))
                            .child(pictured(Text::SceneNewImage, Some(pending))),
                    )
                    .body(
                        kit::buttons()
                            .child(
                                kit::button(
                                    ("accept-scene-image", index),
                                    tr(bardo, Text::AcceptSceneImage),
                                    kit::Lead::Decision,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, id| {
                                            bardo.accept_scene_image(id, index)
                                        });
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    ("reject-scene-image", index),
                                    tr(bardo, Text::RejectSceneImage),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, id| {
                                            bardo.reject_scene_image(id, index)
                                        });
                                    },
                                )),
                            ),
                    )
                    .anchor(TourAnchor::Control(Control::SceneRedraw))
            }
        };

        let mut prompt = InspectorSection::new(tr(bardo, Text::SceneImagePrompt));
        // Drawing while the prompt is open would draw the saved prompt,
        // not the one being typed, so the actions wait for the editor to
        // close.
        if open.is_none() {
            prompt = prompt.action(
                kit::button(
                    ("edit-scene-prompt", index),
                    tr(bardo, Text::EditScenePrompt),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_scene_field(index, SceneText::Image, window, cx)
                })),
            );
        }
        prompt = match editor {
            Some(editor) => prompt.body(editor),
            None => {
                let prompt = prompt.body(
                    kit::well(cx)
                        .text_body()
                        .child(SharedString::from(scene.prompt().as_str().to_owned())),
                );
                match self.real_person_note(scene.prompt().as_str(), cx) {
                    Some(note) => prompt.body(note),
                    None => prompt,
                }
            }
        };
        // The image shows someone as an older portrait did, or was drawn
        // without one: said where drawing again fixes it.
        if self
            .scenes
            .as_ref()
            .is_some_and(|view| view.old_portraits.contains(&index))
        {
            prompt = prompt.body(kit::notice(
                Tone::Warning,
                tr(bardo, Text::SceneOldPortrait),
                cx,
            ));
        }
        if open.is_none() && scene.image().is_some() && !busy && scene.pending().is_none() {
            // Paid: off, and saying why, while the scenes are out of date.
            let redraw = Action::on(
                ("regenerate-scene-image", index),
                tr(bardo, Text::RegenerateSceneImage),
                kit::Rank::Secondary,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_scene(SceneAction::Redraw(index), BudgetConsent::Ask, window, cx);
                }),
            )
            .price(including(
                bardo,
                redraw_price,
                checked,
                Text::PictureReviewIncluded,
            ))
            .disabled(held);
            prompt = prompt.body(kit::anchor_in(
                TourAnchor::Control(Control::SceneRedraw),
                kit::paid_action(redraw),
                Some(&self.inspector_scroll),
            ));
        }

        let place = self.scene_place_section(index, scene, open, busy, cx);
        let cast = self.render_scene_cast(index, scene, open, busy, cx);
        let lead = failure
            .into_iter()
            .chain(Some(media))
            .chain(self.made_note_sections(Made::Pictures, index, cx))
            .collect();
        // What the check says of the prompt stands right over it.
        let rest = self
            .made_note_sections(Made::Plan, index, cx)
            .into_iter()
            .chain(Some(prompt))
            .chain(
                kind.map(|kind| InspectorSection::of([kind]).ruled())
                    .into_iter()
                    .chain(found.map(|found| InspectorSection::of([found]).ruled()))
                    .chain(place)
                    .chain(cast.map(|cast| InspectorSection::of([cast]).ruled()))
                    .map(InspectorSection::second),
            )
            .collect();
        (lead, rest)
    }

    /// What a scene of an ad is (#278): the kinds its product's images
    /// allow, and for a composed scene which of the product's images it
    /// shows, with a warning when that one is small for the frame. `None`
    /// for a project that is no ad: its scenes have no kind.
    fn render_scene_kind(
        &self,
        index: usize,
        scene: &Scene,
        busy: bool,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.scenes.as_ref()?;
        let kinds = &view.kinds;
        if kinds.allowed.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let scenes = view.plan.as_ref().map_or(0, |plan| plan.scenes().len());
        // A clip job saving a scene meanwhile would be written over.
        let locked = busy || view.is_animating();
        let current = scene.kind();
        // A new composed form stands for the kind it will be.
        let composing = self.composed_form_open(index);
        let mut offers: Vec<super::found_scenes::Offer> = SceneKind::ALL
            .into_iter()
            .filter(|kind| {
                !matches!(
                    kind,
                    SceneKind::Composed | SceneKind::Custom | SceneKind::ThreeD
                )
            })
            .filter(|kind| kinds.offers(*kind, index, scenes) || *kind == current)
            .map(|kind| super::found_scenes::Offer {
                segment: kit::Segment::from(tr(bardo, Text::SceneKindName(kind))).disabled(locked),
                chosen: kind == current && !composing,
                on_pick: Box::new(move |this, window, cx| {
                    this.close_new_composed_form(index, cx);
                    this.scene_action(window, cx, |bardo, id| {
                        bardo.set_scene_kind(id, index, kind, None)
                    });
                }),
            })
            .collect();
        // Composed is offered in every ad, by hand (#473).
        offers.push(self.composed_choice(index, scene, locked, cx));
        let choices = super::found_scenes::offered(format!("scene-kind-{index}"), offers, cx);
        let bardo = self.bardo.read(cx);
        let label = h_flex()
            .gap_1()
            .items_center()
            .child(field_label(tr(bardo, Text::SceneKindLabel)))
            .child(guide::info(
                bardo,
                ("scene-kind-info", index),
                tr(bardo, Text::SceneKindHint),
                guide::refs::SCENES_AD,
            ));
        // Which of the product's images a composed scene shows.
        let shown = scene
            .product_image()
            .filter(|_| scene.shows_composed_shot() && !composing);
        let images = shown.map(|shown| {
            let ids: Vec<ProductImageId> = kinds.images.iter().map(|image| image.id).collect();
            v_flex()
                .gap_1()
                .child(field_label(tr(bardo, Text::SceneProductImage)))
                .child(kit::one_of(
                    format!("scene-product-image-{index}"),
                    kinds.images.iter().enumerate().map(|(n, image)| {
                        kit::Segment::from(format!(
                            "{} · {}",
                            n + 1,
                            bardo.text(Text::ProductImageKindName(image.kind))
                        ))
                        .disabled(locked)
                    }),
                    ids.iter().position(|image| *image == shown),
                    cx.listener(move |this, picked: &usize, window, cx| {
                        if let Some(image) = ids.get(*picked).copied() {
                            this.scene_action(window, cx, |bardo, id| {
                                bardo.set_scene_kind(id, index, current, Some(image))
                            });
                        }
                    }),
                    cx,
                ))
        });
        let too_small = shown
            .filter(|shown| kinds.too_small(*shown, &scene.look()))
            .map(|_| {
                kit::notice(Tone::Warning, tr(bardo, Text::SceneImageTooSmall), cx).text_caption()
            });
        let removed = shown
            .filter(|shown| !kinds.images.iter().any(|image| image.id == *shown))
            .map(|_| {
                kit::notice(Tone::Warning, tr(bardo, Text::SceneImageRemoved), cx).text_caption()
            });
        let product = self.render_product_check(index, scene, locked, editing, cx);
        Some(
            v_flex()
                .gap_1()
                .child(label)
                .child(choices)
                .children(images)
                .children(too_small)
                .children(removed)
                .children(product)
                .into_any_element(),
        )
    }

    /// The product in use (#279): its picture beside the real product,
    /// to check by eye. It matches (the check), draw it again (paid), or
    /// show the real image instead (a product shot, free). A picture drawn
    /// without the product says to draw it with the product.
    fn render_product_check(
        &self,
        index: usize,
        scene: &Scene,
        locked: bool,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !scene.shows_product_in_use() {
            return None;
        }
        let view = self.scenes.as_ref()?;
        let bardo = self.bardo.read(cx);
        if scene.image().is_some() && !scene.product_drawn() && !scene.pending_product_drawn() {
            return Some(
                kit::notice(Tone::Warning, tr(bardo, Text::ProductNotDrawn), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        if !scene.product_drawn() {
            return None;
        }
        if scene.product_checked() {
            return Some(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        Icon::new(Lucide::ShieldCheck)
                            .xsmall()
                            .text_color(cx.theme().success),
                    )
                    .child(muted(cx, tr(bardo, Text::ProductCheckedNote)))
                    .into_any_element(),
            );
        }
        let thumb = |path: PathBuf, id: &'static str| {
            div()
                .id((id, index))
                .w_full()
                .max_w(kit::scaled_px(120.))
                .aspect_ratio(1.)
                .rounded_sm()
                .overflow_hidden()
                .border_1()
                .border_color(cx.theme().border)
                .child(img(path).size_full().object_fit(ObjectFit::Contain))
        };
        let drawn = scene.image().map(|image| {
            v_flex()
                .flex_1()
                .min_w_0()
                .child(thumb(bardo.scene_image_path(image), "product-check-drawn"))
        });
        // An idea's reference is its drawn concept image (#280): said so.
        let concept = view.kinds.photo_is_concept;
        let real = view.kinds.photo.clone().map(|path| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(thumb(path, "product-check-real"))
                .child(muted(
                    cx,
                    tr(
                        bardo,
                        if concept {
                            Text::ProductImageKindName(
                                bardo_app::bardo_domain::ProductImageKind::Concept,
                            )
                        } else {
                            Text::ProductRealImage
                        },
                    ),
                ))
        });
        let price = view
            .image_estimates
            .get(index)
            .and_then(|estimate| usual_price(bardo, estimate));
        let price = including(
            bardo,
            price,
            view.reviews.follows,
            Text::PictureReviewIncluded,
        );
        Some(
            kit::anchor(
                TourAnchor::Control(Control::ProductCheck),
                v_flex()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().warning)
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(
                                field_label(tr(
                                    bardo,
                                    if concept {
                                        Text::ConceptCheckTitle
                                    } else {
                                        Text::ProductCheckTitle
                                    },
                                ))
                                .min_w_0(),
                            )
                            .child(guide::info(
                                bardo,
                                ("product-check-info", index),
                                tr(
                                    bardo,
                                    if concept {
                                        Text::ConceptCheckHint
                                    } else {
                                        Text::ProductCheckHint
                                    },
                                ),
                                guide::refs::SCENES_PRODUCT_CHECK,
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_start()
                            .children(drawn)
                            .children(real),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_1()
                            .child(
                                kit::button(
                                    ("product-matches", index),
                                    tr(bardo, Text::ProductMatches),
                                    kit::Rank::Secondary,
                                )
                                .disabled(locked)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, project| {
                                            bardo.check_product_picture(project, index)
                                        });
                                    },
                                )),
                            )
                            .child(
                                kit::paid(
                                    ("product-draw-again", index),
                                    tr(bardo, Text::ProductDrawAgain),
                                    kit::Rank::Secondary,
                                    price,
                                )
                                .disabled(locked || editing || scene.pending().is_some())
                                .held(self.held_for(SceneAction::Redraw(index), cx))
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.run_scene(
                                            SceneAction::Redraw(index),
                                            BudgetConsent::Ask,
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    ("product-use-real", index),
                                    tr(
                                        bardo,
                                        if concept {
                                            Text::ConceptUseImage
                                        } else {
                                            Text::ProductUseRealImage
                                        },
                                    ),
                                    kit::Rank::Quiet,
                                )
                                .disabled(locked)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, project| {
                                            bardo.set_scene_kind(
                                                project,
                                                index,
                                                SceneKind::ProductShot,
                                                None,
                                            )
                                        });
                                    },
                                )),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }

    /// The Scenes stage of the inspector for a scene Bardo composes from
    /// a product image (#278): the picture, its kind and image, and what
    /// composing is. It has no prompt to edit, no place and no people:
    /// nothing of it is drawn.
    fn composed_scene_sections(
        &self,
        index: usize,
        scene: &Scene,
        kind: Option<AnyElement>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<InspectorSection>, Vec<InspectorSection>) {
        let bardo = self.bardo.read(cx);
        let failure = scene.failure().map(|kind| {
            InspectorSection::of([kit::notice(
                Tone::Danger,
                format!(
                    "{} {}",
                    bardo.text(Text::SceneFailed),
                    bardo.text(self.scene_failure(index, kind))
                ),
                cx,
            )
            .into_any_element()])
        });
        let waits = self
            .scenes
            .as_ref()
            .is_some_and(|view| view.missing_shots.contains(&index));
        let frame = self.frame(false, cx);
        let picture = shown_picture(bardo, scene, self.standing_picture(scene, cx), frame, cx);
        let mut media = InspectorSection::of([picture]);
        // Its picture waits to be composed (the video changed shape, or
        // composing failed): made here, for free.
        if waits && !busy {
            media = media.body(
                h_flex().child(
                    kit::button(
                        ("compose-scene", index),
                        tr(bardo, Text::ComposeScene),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.run_scene(
                                SceneAction::Redraw(index),
                                BudgetConsent::Ask,
                                window,
                                cx,
                            );
                        },
                    )),
                ),
            );
            // A picture of before is no picture missing, and the end card's
            // own section says when it is one.
            let card = (self.scenes.as_ref())
                .and_then(|view| view.plan.as_ref())
                .and_then(|plan| plan.end_card());
            let says = match scene.picture() {
                None => Some(Text::SceneNotComposed),
                Some(_) if card == Some(index) => None,
                Some(_) => Some(Text::EndCardOutOfDate),
            };
            if let Some(says) = says {
                media = media.body(muted(cx, tr(bardo, says)));
            }
        }
        let note = muted(cx, tr(bardo, Text::SceneComposed));
        let look = self.render_shot_look(index, scene, busy, cx);
        let cutout = scene.product_image().and_then(|image| {
            self.cutouts
                .iter()
                .map(|(_, panel, _)| panel)
                .find(|panel| {
                    let panel = panel.read(cx);
                    panel.image() == image && panel.has_something()
                })
                .map(|panel| panel.clone().into_any_element())
        });
        let card = self.render_end_card(index, busy, cx);
        let lead = failure.into_iter().chain(Some(media)).collect();
        let rest = kind
            .into_iter()
            .chain(card)
            .chain(cutout)
            .chain(look)
            .map(|block| InspectorSection::of([block]).ruled())
            .chain(Some(InspectorSection::of([note])))
            .collect();
        (lead, rest)
    }

    /// Keeps a panel for each photo the plan's product shots show, to cut
    /// the product out of (#300).
    pub(super) fn follow_cutouts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted: Vec<(ProductId, ProductImageId, bool)> = self
            .scenes
            .as_ref()
            .and_then(|view| {
                let product = view.project.product?;
                let plan = view.plan.as_ref()?;
                let shows = |id| {
                    plan.scenes().iter().any(|scene| {
                        scene.shows_composed_shot() && scene.product_image() == Some(id)
                    })
                };
                Some(
                    view.kinds
                        .images
                        .iter()
                        .filter(|image| image.kind == ProductImageKind::Photo && shows(image.id))
                        .map(|image| (product, image.id, image.cut_out))
                        .collect(),
                )
            })
            .unwrap_or_default();
        self.cutouts.retain(|(product, panel, _)| {
            let image = panel.read(cx).image();
            wanted.iter().any(|(p, i, _)| p == product && *i == image)
        });
        for (product, image, cut_out) in wanted {
            let known = self
                .cutouts
                .iter()
                .find(|(_, panel, _)| panel.read(cx).image() == image)
                .map(|(_, panel, _)| panel.clone());
            let panel = known.unwrap_or_else(|| {
                let bardo = self.bardo.clone();
                let panel = cx.new(|cx| CutoutPanel::new(bardo, product, image, cx));
                let changed = cx.subscribe_in(
                    &panel,
                    window,
                    move |this, _, _: &CutoutChanged, window, cx| {
                        // Shown as chosen at once: composing is free.
                        this.scene_action(window, cx, |bardo, project| {
                            bardo.compose_shots_of(project, image)
                        });
                    },
                );
                self.cutouts.push((product, panel.clone(), changed));
                panel
            });
            panel.update(cx, |panel, cx| panel.follow(cut_out, cx));
        }
    }

    /// How a product shot looks (#285): its layout (where its image
    /// offers more than one), where it sits and its backdrop, with
    /// drawing a backdrop and the drawn ones to keep or discard. Every
    /// change but drawing composes the picture again, for free.
    fn render_shot_look(
        &self,
        index: usize,
        scene: &Scene,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.scenes.as_ref()?;
        let kinds = &view.kinds;
        // An end card of text (#281) has no image, and still a backdrop.
        let image = scene.product_image().and_then(|image| kinds.image(image));
        if image.is_none() && !scene.is_end_card() {
            return None;
        }
        let project = view.project.id;
        let locked = busy || view.is_animating();
        let look = scene.look();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let set = move |next: ShotLook| {
            move |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                this.scene_action(window, cx, |bardo, id| bardo.set_shot_look(id, index, next));
            }
        };
        let label = |text: Text, hint: Option<(Text, &'static str)>| {
            h_flex()
                .gap_1()
                .items_center()
                .child(field_label(tr(bardo, text)))
                .children(hint.map(|(hint, id)| {
                    guide::info(
                        bardo,
                        (id, index),
                        tr(bardo, hint),
                        guide::refs::SCENES_SHOT_LOOK,
                    )
                }))
        };
        // One of a few looks, each composing the picture as it says.
        let looks = |id: String, offered: Vec<(Text, ShotLook)>, chosen: Option<usize>| {
            let (names, nexts): (Vec<_>, Vec<_>) = offered.into_iter().unzip();
            kit::choices(
                id,
                names
                    .into_iter()
                    .map(|name| kit::Segment::from(tr(bardo, name)).disabled(locked)),
                chosen,
                cx.listener(move |this, picked: &usize, window, cx| {
                    if let Some(next) = nexts.get(*picked).copied() {
                        this.scene_action(window, cx, |bardo, id| {
                            bardo.set_shot_look(id, index, next)
                        });
                    }
                }),
                cx,
            )
        };
        let layout = image.filter(|image| image.layouts.len() > 1).map(|image| {
            let shown_layout = look.layout_for(image.kind, image.cut_out);
            v_flex()
                .gap_1()
                .child(label(
                    Text::ShotLayoutLabel,
                    Some((Text::ShotLayoutHint, "shot-layout-info")),
                ))
                .child(
                    // The layout shown is not picked again: it would
                    // compose the same picture once more.
                    looks(
                        format!("shot-layout-{index}"),
                        image
                            .layouts
                            .iter()
                            .map(|layout| {
                                let next = ShotLook {
                                    layout: Some(*layout),
                                    ..look
                                };
                                (Text::ProductLayoutName(*layout), next)
                            })
                            .collect(),
                        image
                            .layouts
                            .iter()
                            .position(|layout| *layout == shown_layout),
                    ),
                )
        });
        // An end card sets its image in the room its text leaves.
        let placement = (!scene.is_end_card()).then(|| {
            v_flex()
                .gap_1()
                .child(label(Text::ShotPlacementLabel, None))
                .child(looks(
                    format!("shot-place-{index}"),
                    ShotPlacement::ALL
                        .map(|placement| {
                            let next = ShotLook { placement, ..look };
                            (Text::ShotPlacementName(placement), next)
                        })
                        .to_vec(),
                    ShotPlacement::ALL
                        .into_iter()
                        .position(|place| place == look.placement),
                ))
        });
        // The colors to build a backdrop from: the image's tones, then
        // white and black.
        let mut colors: Vec<ShotColor> = scene
            .shot()
            .map(|shot| shot.tones.clone())
            .unwrap_or_default();
        for plain in [ShotColor::WHITE, ShotColor::BLACK] {
            if !colors.contains(&plain) {
                colors.push(plain);
            }
        }
        let (from, to, direction) = match look.backdrop {
            ShotBackdrop::Plain {
                from,
                to,
                direction,
            } => (Some(from), Some(to), direction),
            _ => (None, None, BackdropDirection::Down),
        };
        let swatches =
            |row: usize, picked: Option<ShotColor>, pick: &dyn Fn(ShotColor) -> ShotLook| {
                let choices = h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(colors.iter().enumerate().map(|(n, color)| {
                        let [r, g, b] = color.0;
                        let next = pick(*color);
                        kit::press(
                            ("shot-swatch", (index * 4 + row) * 100 + n),
                            format!("#{}", color.hex()),
                        )
                        .chosen(picked == Some(*color))
                        .clear_ring()
                        .size(kit::scaled_px(22.))
                        .rounded_sm()
                        .border_2()
                        .border_color(if picked == Some(*color) {
                            theme.primary
                        } else {
                            theme.border
                        })
                        .bg(rgb((u32::from(r) << 16)
                            | (u32::from(g) << 8)
                            | u32::from(b)))
                        .when(!locked, |swatch| {
                            swatch.cursor_pointer().on_click(cx.listener(set(next)))
                        })
                    }));
                kit::grouped(kit::Ways::Both, choices)
            };
        let first = swatches(0, from, &|color| ShotLook {
            backdrop: ShotBackdrop::Plain {
                from: color,
                to: to.filter(|to| Some(*to) != from).unwrap_or(color),
                direction,
            },
            ..look
        });
        let second = from.map(|from| {
            // Picking the first color again here makes it one color.
            swatches(1, to, &|color| ShotLook {
                backdrop: ShotBackdrop::Plain {
                    from,
                    to: color,
                    direction,
                },
                ..look
            })
        });
        let directions = from
            .zip(to)
            .filter(|(from, to)| from != to)
            .map(|(from, to)| {
                looks(
                    format!("shot-direction-{index}"),
                    BackdropDirection::ALL
                        .map(|way| {
                            let next = ShotLook {
                                backdrop: ShotBackdrop::Plain {
                                    from,
                                    to,
                                    direction: way,
                                },
                                ..look
                            };
                            (Text::BackdropDirectionName(way), next)
                        })
                        .to_vec(),
                    BackdropDirection::ALL
                        .into_iter()
                        .position(|way| way == direction),
                )
            });
        // It stands beside the colors and the drawn backdrops, so it says
        // by itself whether it is the one in force.
        let is_auto = look.backdrop == ShotBackdrop::Auto;
        let auto = kit::toggle_chip(
            ("shot-backdrop-auto", index),
            tr(bardo, Text::ShotBackdropAuto),
            is_auto,
            cx,
        )
        .disabled(locked && !is_auto)
        .when(!is_auto, |chip| {
            chip.on_click(cx.listener(set(ShotLook {
                backdrop: ShotBackdrop::Auto,
                ..look
            })))
        });
        // A backdrop is drawn in the video's frame, so it is shown whole.
        let wide = scene
            .shot()
            .is_some_and(|shot| shot.aspect == AspectRatio::Landscape);
        let (thumb_w, thumb_h) = if wide { (96., 54.) } else { (54., 96.) };
        let thumb = |id: (&'static str, usize), name: SharedString, path: PathBuf, picked: bool| {
            let size = (kit::scaled_px(thumb_w), kit::scaled_px(thumb_h));
            kit::picture_choice(id, name, path, size, picked, cx)
        };
        let kept: Vec<_> = kinds
            .kept_backdrops()
            .enumerate()
            .map(|(n, backdrop)| {
                let id = backdrop.id;
                let picked = look.drawn_backdrop() == Some(id);
                let next = ShotLook {
                    backdrop: ShotBackdrop::Drawn(id),
                    ..look
                };
                v_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        thumb(
                            ("shot-backdrop-kept", index * 100 + n),
                            bardo
                                .text_with(
                                    Text::ShotBackdropDrawnOne,
                                    &[("n", &(n + 1).to_string())],
                                )
                                .into(),
                            bardo.shot_backdrop_path(project, backdrop),
                            picked,
                        )
                        .tipped()
                        .when(!locked, |thumb| {
                            thumb.cursor_pointer().on_click(cx.listener(set(next)))
                        }),
                    )
                    // Refused, with its reason, while a scene shows it.
                    .child(
                        kit::button(
                            ("discard-kept-backdrop", index * 100 + n),
                            tr(bardo, Text::DiscardShotBackdrop),
                            kit::Rank::Quiet,
                        )
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.scene_action(window, cx, |bardo, project| {
                                    bardo.discard_shot_backdrop(project, id)
                                });
                            },
                        )),
                    )
                    .into_any_element()
            })
            .collect();
        let drawn = (!kept.is_empty()).then(|| {
            v_flex()
                .gap_1()
                .child(muted(cx, tr(bardo, Text::ShotBackdropDrawn)))
                .child(kit::grouped(
                    kit::Ways::Both,
                    h_flex().flex_wrap().gap_2().children(kept),
                ))
        });
        let waiting = kinds.backdrops_to_review().next().is_some();
        let review: Vec<_> = kinds
            .backdrops_to_review()
            .enumerate()
            .map(|(n, backdrop)| {
                let id = backdrop.id;
                v_flex()
                    .gap_1()
                    .child(muted(cx, tr(bardo, Text::ShotBackdropToReview)))
                    .child(
                        kit::buttons()
                            .items_end()
                            .child(thumb(
                                ("shot-backdrop-review", index * 100 + n),
                                tr(bardo, Text::ShotBackdropToReview),
                                bardo.shot_backdrop_path(project, backdrop),
                                false,
                            ))
                            .child(
                                kit::button(
                                    ("keep-shot-backdrop", index * 100 + n),
                                    tr(bardo, Text::KeepShotBackdrop),
                                    kit::Rank::Secondary,
                                )
                                .disabled(locked)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, project| {
                                            bardo.keep_shot_backdrop(project, id, Some(index))
                                        });
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    ("discard-shot-backdrop", index * 100 + n),
                                    tr(bardo, Text::DiscardShotBackdrop),
                                    kit::Rank::Quiet,
                                )
                                .disabled(locked)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, project| {
                                            bardo.discard_shot_backdrop(project, id)
                                        });
                                    },
                                )),
                            ),
                    )
            })
            .collect();
        let draw: AnyElement = if kinds.drawing_backdrop {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().xsmall())
                .child(muted(cx, tr(bardo, Text::DrawingShotBackdrop)))
                .into_any_element()
        } else {
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(
                    // One backdrop waits for its review before another
                    // is paid for. Drawing one does not follow the
                    // narration, so a stale plan does not hold it.
                    kit::paid(
                        ("draw-shot-backdrop", index),
                        tr(bardo, Text::DrawShotBackdrop),
                        kit::Rank::Secondary,
                        usual_price(bardo, &kinds.backdrop_estimate),
                    )
                    .disabled(waiting)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.run_scene(SceneAction::DrawBackdrop, BudgetConsent::Ask, window, cx);
                    }))
                    .mark(guide::info(
                        bardo,
                        ("draw-shot-backdrop-info", index),
                        tr(bardo, Text::DrawShotBackdropHint),
                        guide::refs::SCENES_SHOT_LOOK,
                    )),
                )
                .into_any_element()
        };
        let backdrop = v_flex()
            .gap_1()
            .child(label(
                Text::ShotBackdropLabel,
                Some((Text::ShotBackdropHint, "shot-backdrop-info")),
            ))
            .child(h_flex().child(auto))
            .child(muted(cx, tr(bardo, Text::ShotBackdropFrom)))
            .child(first)
            .children(second.map(|second| {
                v_flex()
                    .gap_1()
                    .child(muted(cx, tr(bardo, Text::ShotBackdropTo)))
                    .child(second)
            }))
            .children(directions)
            .children(drawn)
            .children(review)
            .child(draw);
        Some(
            kit::anchor(
                TourAnchor::Control(Control::ShotLook),
                v_flex()
                    .gap_3()
                    .children(layout)
                    .children(placement)
                    .child(backdrop),
            )
            .into_any_element(),
        )
    }

    /// The place scene `index` is at (#258), as a fact: its name, with
    /// editing its description as the quiet action; under it the
    /// description, and saving the place to the World. `None` for a
    /// scene at no named place.
    fn scene_place_section(
        &self,
        index: usize,
        scene: &Scene,
        open: Option<SceneText>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<InspectorSection> {
        let plan = self.scenes.as_ref()?.plan.as_ref()?;
        let at = scene.place()?;
        let place = plan.place(at).ok()?.clone();
        // An edited prompt that stopped naming the place left it.
        let left = plan.scene_place(index).is_none();
        let editor = (open == Some(SceneText::Place(at)))
            .then(|| self.render_prompt_editor(index, place.name.clone().into(), None, cx));
        let bardo = self.bardo.read(cx);
        let mut section = InspectorSection::new(tr(bardo, Text::ScenePlace))
            .value(place.name.clone())
            .beside(guide::info(
                bardo,
                ("scene-place-info", index),
                tr(bardo, Text::ScenePlaceHint),
                guide::refs::SCENES_SAME_PLACE,
            ))
            .ruled();
        if place.is_edited() {
            section = section.beside(kit::chip(Tone::Info, tr(bardo, Text::PlaceEdited), cx));
        }
        if place.item().is_some() {
            section = section.beside(kit::chip(
                Tone::Neutral,
                tr(bardo, Text::ScenesPlaceFromWorld),
                cx,
            ));
        }
        if open.is_none() && !busy {
            section = section.action(
                kit::button(
                    ("edit-place", index),
                    tr(bardo, Text::EditPlaceDescription),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_scene_field(index, SceneText::Place(at), window, cx)
                })),
            );
        }
        section = match editor {
            Some(editor) => section.body(editor),
            None => section.body(
                kit::well(cx)
                    .text_body()
                    .child(SharedString::from(place.description().as_str().to_owned())),
            ),
        };
        if left {
            section = section.body(muted(cx, tr(bardo, Text::ScenePlaceLeft)));
        }
        if open.is_none() && !busy && place.item().is_none() {
            section = section.body(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(kit::line_start(
                        kit::button(
                            ("save-place-world", index),
                            tr(bardo, Text::ScenesPlaceSaveProject),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.save_place_to_world(at, false, window, cx)
                            },
                        )),
                    ))
                    .child(
                        kit::button(
                            ("save-place-library", index),
                            tr(bardo, Text::ScenesPlaceSaveGlobal),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.save_place_to_world(at, true, window, cx)
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        ("save-place-info", index),
                        tr(bardo, Text::ScenesPlaceSaveHint),
                        guide::refs::SCENES_PLACE_WORLD,
                    )),
            );
        }
        Some(section)
    }

    /// The recurring people (#246) and objects (#361) scene `index` shows,
    /// each kind under its own title. `None` for a scene that shows nothing
    /// that recurs.
    fn render_scene_cast(
        &self,
        index: usize,
        scene: &Scene,
        open: Option<SceneText>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let groups: Vec<AnyElement> = CastKind::ALL
            .into_iter()
            .filter_map(|kind| self.render_scene_members(index, scene, kind, open, busy, cx))
            .collect();
        (!groups.is_empty()).then(|| v_flex().gap_3().children(groups).into_any_element())
    }

    /// The recurring members of `kind` scene `index` shows: each one's
    /// portrait (an object's picture), name and look, with editing the look
    /// and drawing the picture again. `None` when it shows none of them.
    fn render_scene_members(
        &self,
        index: usize,
        scene: &Scene,
        kind: CastKind,
        open: Option<SceneText>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.scenes.as_ref()?;
        let plan = view.plan.as_ref()?;
        let members: Vec<(usize, CastMember)> = scene
            .cast()
            .iter()
            .filter_map(|&member| Some((member, plan.cast_member(member).ok()?.clone())))
            .filter(|(_, member)| member.kind() == kind)
            .collect();
        if members.is_empty() {
            return None;
        }
        let texts = MemberTexts::of(kind);
        let editors: Vec<Option<AnyElement>> = members
            .iter()
            .map(|(member, cast)| {
                (open == Some(SceneText::Cast(*member))).then(|| {
                    self.render_prompt_editor(index, cast.name.to_owned().into(), None, cx)
                })
            })
            .collect();
        let marks: Vec<Option<AnyElement>> = members
            .iter()
            .map(|(_, cast)| {
                let made = cast.portrait()?.generation.id;
                self.run_ahead
                    .update(cx, |panel, cx| panel.portrait_unseen_mark(made, cx))
            })
            .collect();
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let theme = cx.theme();
        // A portrait and a three-view sheet are one picture each.
        let picture_price = self
            .scenes
            .as_ref()
            .and_then(|view| view.sheet_estimate.as_ref())
            .and_then(|estimate| usual_price(bardo, estimate));
        let rows = members.into_iter().zip(editors).zip(marks).map(
            |(((member, cast), editor), unseen)| {
                let portrait = div()
                    .w(kit::scaled_px(56.))
                    .h(kit::scaled_px(84.))
                    .flex_none()
                    .rounded(t.radius)
                    .overflow_hidden()
                    .bg(t.sunken);
                let portrait = match cast.portrait() {
                    Some(image) => portrait
                        .child(
                            img(bardo.scene_image_path(image))
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        )
                        .into_any_element(),
                    None => portrait.into_any_element(),
                };
                let name = h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .gap_y_1()
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .text_body()
                            .font_semibold()
                            .child(SharedString::from(cast.name.clone())),
                    )
                    .when(cast.character().is_some(), |row| {
                        row.child(kit::chip(Tone::Info, tr(bardo, Text::CastFromWorld), cx))
                    })
                    .children(unseen)
                    .when(cast.is_edited(), |row| {
                        row.child(kit::chip(Tone::Info, tr(bardo, Text::CastEdited), cx))
                    })
                    .when(cast.is_described_only(), |row| {
                        row.child(kit::chip(
                            Tone::Warning,
                            tr(bardo, texts.described_only),
                            cx,
                        ))
                    });
                let description: AnyElement = match editor {
                    Some(editor) => editor,
                    None => kit::well(cx)
                        .text_caption()
                        .child(SharedString::from(cast.description().as_str().to_owned()))
                        .into_any_element(),
                };
                let failure = cast.failure().map(|kind| {
                    kit::notice(
                        Tone::Danger,
                        format!(
                            "{} {}",
                            bardo.text(texts.failed),
                            bardo.text(view.portrait_failure(member, kind))
                        ),
                        cx,
                    )
                    .text_caption()
                });
                // Without a portrait: it comes with the next drawing, or the
                // user chose to go without one.
                let described_only = cast.is_described_only();
                let later = (described_only || cast.portrait().is_none()).then(|| {
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(
                            bardo,
                            if described_only {
                                texts.described_only_hint
                            } else {
                                texts.later
                            },
                        ))
                });
                let in_world = cast.character().is_some();
                let save = (open.is_none() && !busy && !in_world).then(|| {
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .items_center()
                        .child(kit::line_start(
                            kit::button(
                                ("save-cast-world", member),
                                tr(bardo, Text::CastSaveToWorld),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.save_cast_to_world(member, false, window, cx)
                                },
                            )),
                        ))
                        .child(
                            kit::button(
                                ("save-cast-library", member),
                                tr(bardo, Text::CastSaveToLibrary),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.save_cast_to_world(member, true, window, cx)
                                },
                            )),
                        )
                        .child(guide::info(
                            bardo,
                            ("save-cast-info", member),
                            tr(bardo, texts.save_hint),
                            guide::refs::WORLD_SAVE,
                        ))
                });
                let actions = (open.is_none() && !busy).then(|| {
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(kit::line_start(
                            kit::button(
                                ("edit-cast", member),
                                tr(bardo, texts.edit),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.show_scene_field(
                                        index,
                                        SceneText::Cast(member),
                                        window,
                                        cx,
                                    )
                                },
                            )),
                        ))
                        // Going without a portrait is the user's to choose
                        // for anyone, and taken back from the same place.
                        .when(described_only, |row| {
                            row.child(
                                kit::button(
                                    ("use-portrait", member),
                                    tr(bardo, texts.use_picture),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, id| {
                                            bardo.set_cast_described_only(id, member, false)
                                        });
                                    },
                                )),
                            )
                        })
                        .when(!described_only, |row| {
                            row.child(
                                kit::button(
                                    ("draw-without-portrait", member),
                                    tr(bardo, texts.draw_without),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, id| {
                                            bardo.set_cast_described_only(id, member, true)
                                        });
                                    },
                                )),
                            )
                        })
                        .when(
                            !described_only
                                && (cast.portrait().is_some() || cast.failure().is_some()),
                            |row| {
                                row.child(
                                    kit::paid(
                                        ("redraw-portrait", member),
                                        tr(bardo, texts.redraw),
                                        kit::Rank::Secondary,
                                        picture_price.clone(),
                                    )
                                    .held(self.held_for(SceneAction::RedrawPortrait(member), cx))
                                    .on_click(cx.listener(
                                        move |this, _: &ClickEvent, window, cx| {
                                            this.run_scene(
                                                SceneAction::RedrawPortrait(member),
                                                BudgetConsent::Ask,
                                                window,
                                                cx,
                                            );
                                        },
                                    )),
                                )
                            },
                        )
                });
                // The three-view sheet (#680): drawn from the portrait when
                // asked, with its price beside the button.
                let sheet = cast.takes_sheet().then(|| {
                    let drawn = cast.sheet();
                    let label = h_flex()
                        .gap_1()
                        .items_center()
                        .child(field_label(tr(bardo, Text::CastSheet)))
                        .child(guide::info(
                            bardo,
                            ("cast-sheet-info", member),
                            tr(bardo, Text::CastSheetHint),
                            guide::refs::SCENES_SHEET,
                        ));
                    let picture = drawn.map(|image| {
                        div()
                            .w(kit::scaled_px(149.))
                            .max_w_full()
                            .h(kit::scaled_px(84.))
                            .flex_none()
                            .rounded(t.radius)
                            .overflow_hidden()
                            .bg(t.sunken)
                            .child(
                                img(bardo.scene_image_path(image))
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            )
                    });
                    let buttons = (open.is_none() && !busy).then(|| {
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .items_center()
                            .child(
                                kit::paid(
                                    ("draw-cast-sheet", member),
                                    tr(
                                        bardo,
                                        if drawn.is_some() {
                                            Text::CastSheetRedraw
                                        } else {
                                            Text::CastSheetDraw
                                        },
                                    ),
                                    kit::Rank::Secondary,
                                    picture_price.clone(),
                                )
                                .held(self.held_for(SceneAction::DrawSheet(member), cx))
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.run_scene(
                                            SceneAction::DrawSheet(member),
                                            BudgetConsent::Ask,
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .when(drawn.is_some(), |row| {
                                row.child(
                                    kit::button(
                                        ("remove-cast-sheet", member),
                                        tr(bardo, Text::CastSheetRemove),
                                        kit::Rank::Quiet,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _: &ClickEvent, window, cx| {
                                            this.scene_action(window, cx, |bardo, id| {
                                                bardo.remove_cast_sheet(id, member)
                                            });
                                        },
                                    )),
                                )
                            })
                    });
                    v_flex()
                        .gap_1()
                        .min_w_0()
                        .child(label)
                        .children(picture)
                        .children(buttons)
                });
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(portrait)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(name)
                            .child(description)
                            .children(failure)
                            .children(later)
                            .children(actions)
                            .children(sheet)
                            .children(save),
                    )
                    .into_any_element()
            },
        );
        let title = h_flex()
            .gap_1()
            .items_center()
            .child(field_label(tr(bardo, texts.title)))
            .child(guide::info(
                bardo,
                (texts.info_id, index),
                tr(bardo, texts.hint),
                texts.guide,
            ));
        Some(
            v_flex()
                .gap_2()
                .child(title)
                .children(rows)
                .into_any_element(),
        )
    }

    /// A plan or image job running, or why the last one stopped.
    pub(super) fn scenes_job(&self, job: &Job, cx: &App) -> Option<Notice> {
        let bardo = self.bardo.read(cx);
        let running = if job.kind() == bardo_app::bardo_domain::JobKind::ScenePlan {
            Text::ScenesPlanning
        } else {
            Text::ScenesDrawing
        };
        match job.state() {
            JobState::Queued | JobState::Running => Some(
                Notice::brief(
                    "scenes-job",
                    Tone::Info,
                    format!(
                        "{} {}%",
                        bardo.text(running),
                        job.progress().permille() / 10
                    ),
                )
                .working(),
            ),
            JobState::Failed => Some(Notice::failed(
                "scenes-failure",
                tr(bardo, Text::ScenesStopped),
                Some(job.failure()?),
                bardo,
            )),
            JobState::Cancelled | JobState::Done => None,
        }
    }

    /// What a prompt for a model that draws or animates says when it names
    /// a real person of the video's dossier (#435): it is not sent until
    /// the name is gone.
    pub(super) fn real_person_note(&self, prompt: &str, cx: &App) -> Option<AnyElement> {
        let name = self.real_people.named_in(prompt)?;
        let bardo = self.bardo.read(cx);
        Some(
            kit::notice(
                Tone::Warning,
                SharedString::from(
                    bardo.text_with(Text::DossierPromptRealPerson, &[("name", name)]),
                ),
                cx,
            )
            .text_caption()
            .into_any_element(),
        )
    }

    /// The open prompt editor of scene `index`, with `hint` above its
    /// buttons.
    fn render_prompt_editor(
        &self,
        index: usize,
        name: SharedString,
        hint: Option<Text>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let typed = self.scene_editor.read(cx).value().to_string();
        let real_person = self.real_person_note(&typed, cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        // A note's *Edit prompt* opens it under the notes: it shows itself,
        // in the scroll of the view it stands in.
        let scroll = match crate::layout::scenes_form(cx) {
            ScenesForm::Reading => &self.scene_scroll,
            ScenesForm::Table | ScenesForm::Gallery => &self.inspector_scroll,
        };
        v_flex()
            .relative()
            .gap_1()
            .child(kit::text_area(&self.scene_editor).called(name))
            .children(real_person)
            .children(self.scene_field_error.map(|error| {
                kit::notice(Tone::Danger, tr(bardo, Text::SceneFieldError(error)), cx)
                    .text_caption()
            }))
            .children(hint.map(|hint| {
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, hint))
            }))
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            ("save-scene-prompt", index),
                            tr(bardo, Text::SaveScenePrompt),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.save_scene_prompt(window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            ("cancel-scene-prompt", index),
                            tr(bardo, Text::CancelScenePrompt),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                if let Some((plan, index, text)) = this.editing_scene.take() {
                                    this.settle_text(TypedText::Scene(plan, index, text));
                                }
                                this.scene_field_error = None;
                                cx.notify();
                            },
                        )),
                    )
                    .children(
                        self.scene_unsaved(cx)
                            .then(|| self.unsaved_chip("scene-unsaved", cx)),
                    ),
            )
            .child(kit::reveal_once(
                Rc::clone(&self.made_review.reveal),
                Some(scroll),
            ))
            .into_any_element()
    }

    /// Scene `index`'s camera (#605): where it stands, its lens, how it
    /// moves and what the viewer learns, each a line with its own edit,
    /// which the clip's prompt follows.
    fn render_scene_camera(
        &self,
        index: usize,
        scene: &Scene,
        open: Option<SceneText>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows: Vec<AnyElement> = CameraField::ALL
            .into_iter()
            .map(|field| {
                let label = tr(
                    self.bardo.read(cx),
                    match field {
                        CameraField::Position => Text::CameraPosition,
                        CameraField::Lens => Text::CameraLens,
                        CameraField::Movement => Text::CameraMovement,
                        CameraField::Learns => Text::CameraLearns,
                    },
                );
                if open == Some(SceneText::Camera(field)) {
                    let editor =
                        self.render_prompt_editor(index, label.clone(), Some(Text::CameraHint), cx);
                    return v_flex()
                        .w_full()
                        .gap_1()
                        .child(field_label(label).debug_selector(|| "camera-editor-label".into()))
                        .child(editor)
                        .into_any_element();
                }
                let bardo = self.bardo.read(cx);
                let value = scene.camera().get(field);
                let shown = match value.is_empty() {
                    true => tr(bardo, Text::CameraNotSet),
                    false => SharedString::from(value.to_owned()),
                };
                let muted_value = value.is_empty();
                let edit = kit::button(
                    ElementId::NamedInteger(format!("edit-camera-{field:?}").into(), index as u64),
                    tr(bardo, Text::EditCameraField),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_scene_field(index, SceneText::Camera(field), window, cx)
                }));
                // The *Edit* of this line, not of the one under it.
                let edit = kit::about(
                    div(),
                    ElementId::NamedInteger(format!("camera-{field:?}").into(), index as u64),
                    label.clone(),
                )
                .child(edit);
                let value = match muted_value {
                    true => muted(cx, shown),
                    false => shown.into_any_element(),
                };
                kit::labelled(label, value, open.is_none().then_some(edit)).into_any_element()
            })
            .collect();
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_caption()
                    .font_semibold()
                    .child(tr(bardo, Text::SceneCamera)),
            )
            .children(rows)
            .into_any_element()
    }

    /// Runs a motion guide action (#625) of scene `index` and shows what
    /// went wrong.
    fn guide_action<T>(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&bardo_app::Bardo, VideoProjectId) -> Result<T, SceneGuideError>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let result = action(self.bardo.read(cx), id);
        // Who was to check cannot: said at the scene's own button.
        self.guide_refused = match &result {
            Err(SceneGuideError::Checker(error)) => Some((index, error.message())),
            _ => None,
        };
        self.scenes_error = result
            .as_ref()
            .err()
            .filter(|_| self.guide_refused.is_none())
            .map(SceneGuideError::message);
        self.load(window, cx);
        cx.notify();
    }

    /// Scene `index`'s motion guide (#625): *Make a motion guide* with the
    /// renderer the settings pick (or a choice of them), the guide being
    /// made, its contact sheet, what drew it, *Play*, *Approve* and
    /// *Remove*. Nothing for a scene that offers none and has none.
    fn render_scene_guide(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.scene_guides.get(index)?;
        let making = view.job.as_ref().is_some_and(|job| job.state().is_active());
        let shots = self.render_guide_shots(index, view, making, cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let failed = view
            .job
            .as_ref()
            .filter(|job| job.state() == JobState::Failed)
            .and_then(|job| job.failure())
            .map(|failure| failure.detail.clone());
        let unavailable = match &view.offer {
            GuideOffer::None(GuideUnavailable::ModelTakesNone) => {
                Some(Text::MotionGuideModelTakesNone)
            }
            GuideOffer::None(GuideUnavailable::Length) => Some(Text::MotionGuideLength),
            _ => None,
        };
        if view.guide.is_none() && !making && matches!(view.offer, GuideOffer::None(_)) {
            // A scene that cannot have a guide says why only when its model
            // is the reason; otherwise the part stays away.
            let text = unavailable?;
            return Some(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, text))
                    .into_any_element(),
            );
        }
        let title = h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_caption()
                    .font_semibold()
                    .child(tr(bardo, Text::MotionGuideTitle)),
            )
            .child(guide::info(
                bardo,
                ("scene-guide-info", index),
                tr(bardo, Text::MotionGuideHint),
                guide::refs::CLIPS_MOTION_GUIDE,
            ));
        // The buttons that make it: the settings' renderer, or one per
        // renderer that draws this shape when the settings ask.
        let make: Option<AnyElement> = match &view.offer {
            GuideOffer::Ready {
                renderer,
                drawable,
                refused,
                estimate,
                usual,
                ..
            } if !making => {
                let again = view.guide.is_some();
                let picked = renderer.filter(|id| drawable.contains(id));
                let choices: Vec<GuideRendererId> = match picked {
                    Some(id) => vec![id],
                    None => drawable.clone(),
                };
                let label = |id: GuideRendererId| -> SharedString {
                    match (picked.is_some(), again) {
                        (true, false) => tr(bardo, Text::MotionGuideMake),
                        (true, true) => tr(bardo, Text::MotionGuideMakeAgain),
                        (false, _) => SharedString::from(match id {
                            GuideRendererId::Rust => "Rust",
                            GuideRendererId::Cpp => "C++",
                        }),
                    }
                };
                let price = written_and_checked_price(bardo, estimate, *usual, self.checker_name());
                let buttons: Vec<AnyElement> = choices
                    .into_iter()
                    .map(|id| {
                        kit::paid(
                            ElementId::NamedInteger(
                                format!("scene-guide-make-{}", id.code()).into(),
                                index as u64,
                            ),
                            label(id),
                            kit::Rank::Secondary,
                            price.clone(),
                        )
                        .held(self.waits_for_clip_text(index, cx))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.guide_action(index, window, cx, |bardo, project| {
                                bardo.make_scene_guide(project, index, id, BudgetConsent::Ask)
                            });
                        }))
                        .into_any_element()
                    })
                    .collect();
                // The settings' renderer does not draw this shape (C++ and
                // a tall video): said, with the others offered.
                let tall = renderer
                    .filter(|id| refused.iter().any(|no| no.renderer == *id))
                    .map(|_| {
                        kit::notice(Tone::Info, tr(bardo, Text::MotionGuideCppTall), cx)
                            .text_caption()
                    });
                Some(
                    v_flex()
                        .gap_1()
                        .children(tall)
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .items_center()
                                .when(picked.is_none(), |row| {
                                    row.child(
                                        div()
                                            .text_caption()
                                            .child(tr(bardo, Text::MotionGuideDrawWith)),
                                    )
                                })
                                .children(buttons),
                        )
                        .children(
                            self.guide_refused
                                .filter(|(at, _)| *at == index)
                                .map(|(_, why)| check_refusal(bardo, why, cx)),
                        )
                        .into_any_element(),
                )
            }
            _ => None,
        };
        let progress = making.then(|| {
            h_flex().gap_2().items_center().child(Spinner::new()).child(
                div()
                    .text_caption()
                    .child(tr(bardo, Text::MotionGuideMaking)),
            )
        });
        let failure = failed.filter(|_| !making).map(|reason| {
            let text = bardo.text_with(Text::MotionGuideFailed, &[("reason", &reason)]);
            kit::notice(Tone::Warning, SharedString::from(text), cx).text_caption()
        });
        let current = view.guide.as_ref().map(|saved| {
            let device = match saved.device.as_str() {
                "cpu" => bardo.text(Text::MotionGuideProcessor).into_owned(),
                "" => "—".to_owned(),
                name => name.to_owned(),
            };
            let renderer = match saved.renderer() {
                Some(GuideRendererId::Cpp) => "C++",
                _ => "Rust",
            };
            let drawn_by = bardo.text_with(
                Text::MotionGuideDrawnBy,
                &[("renderer", renderer), ("device", &device)],
            );
            // The sheet's place is held at the sheet's own shape: a
            // picture as wide as its column and no size of its own takes
            // the file's height, which leaves bands above and below.
            // A guide whose size cannot be told (a shape no longer known)
            // still shows its sheet, at the file's own size.
            let sheet = view.sheet.clone().map(|path| {
                let picture = img(path).object_fit(ObjectFit::Contain);
                match view.sheet_size {
                    Some((w, h)) => div()
                        .w_full()
                        .aspect_ratio(w as f32 / h.max(1) as f32)
                        .rounded(look(cx).tokens.radius)
                        .overflow_hidden()
                        .child(picture.size_full()),
                    None => div().w_full().child(picture.w_full()),
                }
            });
            let check = (!saved.check.is_empty()).then(|| {
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(bardo.text_with(
                        Text::MotionGuideCheckNote,
                        &[("note", &saved.check)],
                    )))
            });
            // A sentence, so a notice: it wraps in a narrow panel where a
            // chip would cut what waiting means.
            let state = match saved.approved {
                true => kit::notice(Tone::Success, tr(bardo, Text::MotionGuideApproved), cx),
                false => kit::notice(Tone::Warning, tr(bardo, Text::MotionGuideWaiting), cx),
            }
            .text_caption();
            let file = view.file.clone();
            let play = kit::button(
                ("scene-guide-play", index),
                tr(bardo, Text::MotionGuidePlay),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                if let Some(path) = &file {
                    cx.open_with_system(path);
                }
            }));
            let approve = (!saved.approved && !making).then(|| {
                kit::button(
                    ("scene-guide-approve", index),
                    tr(bardo, Text::MotionGuideApprove),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.guide_action(index, window, cx, |bardo, project| {
                        bardo.approve_scene_guide(project, index)
                    });
                }))
            });
            let remove = (!making).then(|| {
                kit::button(
                    ("scene-guide-remove", index),
                    tr(bardo, Text::MotionGuideRemove),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.guide_action(index, window, cx, |bardo, project| {
                        bardo.remove_scene_guide(project, index)
                    });
                }))
            });
            v_flex()
                .gap_1()
                .children(sheet)
                .child(state)
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(drawn_by)),
                )
                .children(check)
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(play)
                        .children(approve)
                        .children(remove),
                )
                .children(shots)
        });
        Some(
            v_flex()
                .gap_1()
                .child(title)
                .children(current)
                .children(progress)
                .children(failure)
                .children(make)
                .into_any_element(),
        )
    }

    /// The shots of scene `index`'s guide (#645), each with *Fix this
    /// shot* or why it cannot be fixed on its own. Nothing for a guide of
    /// one shot.
    fn render_guide_shots(
        &self,
        index: usize,
        view: &SceneGuideView,
        making: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if view.shots.len() < 2 {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let seconds = |ms: u64| format!("{:.1}", ms as f64 / 1000.0);
        // A reason every shot shares (the guide waits for approval, the
        // clip is a draft) is said once, under the title.
        let first = view.shots[0].fix.refused;
        let shared = first.filter(|_| view.shots.iter().all(|shot| shot.fix.refused == first));
        let rows: Vec<AnyElement> = view
            .shots
            .iter()
            .map(|shot| {
                let span = &shot.fix.span;
                let number = (span.index + 1).to_string();
                let line = bardo.text_with(
                    Text::MotionGuideShotLine,
                    &[
                        ("n", &number),
                        ("name", &span.name),
                        ("from", &seconds(span.from_ms)),
                        ("to", &seconds(span.to_ms)),
                    ],
                );
                // Why this shot alone cannot be fixed goes under its
                // own line, where it reads as that shot's.
                let reason = shot
                    .fix
                    .refused
                    .filter(|_| shared.is_none())
                    .map(|refused| {
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, shot_refusal_text(refused)))
                    });
                let action: Option<AnyElement> = match shot.fix.refused {
                    None if !making => {
                        let price = (shot.estimate.as_ref())
                            .and_then(|estimate| usual_price(bardo, estimate));
                        let shot_index = span.index;
                        kit::paid(
                            ElementId::NamedInteger(
                                format!("scene-guide-fix-shot-{shot_index}").into(),
                                index as u64,
                            ),
                            tr(bardo, Text::MotionGuideFixShot),
                            kit::Rank::Quiet,
                            price,
                        )
                        .held(self.waits_for_text(SceneAction::FixShot(index, shot_index), cx))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.run_scene(
                                SceneAction::FixShot(index, shot_index),
                                BudgetConsent::Ask,
                                window,
                                cx,
                            );
                        }))
                        .into_any_element()
                        .into()
                    }
                    _ => None,
                };
                // The action holds the row's end, beside the shot's line
                // where both fit and under it where they do not, so the
                // actions of a list fall in one column at any width and
                // a shot's line is never squeezed into a few words a line.
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_x_2()
                    .items_center()
                    .child(
                        v_flex()
                            .max_w_full()
                            .child(div().text_caption().child(SharedString::from(line)))
                            .children(reason),
                    )
                    .children(action.map(|action| div().flex_none().ml_auto().child(action)))
                    .into_any_element()
            })
            .collect();
        Some(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            div()
                                .text_caption()
                                .font_semibold()
                                .child(tr(bardo, Text::MotionGuideShots)),
                        )
                        .child(guide::info(
                            bardo,
                            ("scene-guide-shots-info", index),
                            tr(bardo, Text::MotionGuideShotsHint),
                            guide::refs::CLIPS_MOTION_GUIDE,
                        )),
                )
                .children(shared.map(|refused| {
                    div()
                        .w_full()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, shot_refusal_text(refused)))
                }))
                .children(rows)
                .into_any_element(),
        )
    }

    /// Opens a clip in the system's video player.
    pub(super) fn play_clip(&mut self, clip: &SceneClip, cx: &mut Context<Self>) {
        let path = self.bardo.read(cx).scene_clip_path(clip);
        cx.open_with_system(&path);
    }

    /// A new clip waiting beside the one in use, with its decision: what it
    /// is, playing it, using it or not. It leads the inspector, over what
    /// the check noted on it: that is judged by playing it.
    fn render_pending_clip(
        &self,
        index: usize,
        scene: &Scene,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let models = &self.scenes.as_ref()?.clips.models;
        let clip = scene.pending_clip()?;
        let played = clip.clone();
        let card = kit::card(cx)
            .p_2()
            .gap_2()
            .border_color(look(cx).tokens.accent_edge)
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ScenePendingClipTitle)),
                    )
                    .child(kit::fact(
                        &crate::parts::Fact::new(clip_record(bardo, models, clip)),
                        cx,
                    ))
                    .children(clip_references(
                        bardo,
                        ("pending-clip-references", index),
                        clip,
                    ))
                    .when(clip.follows.is_some(), |row| {
                        row.child(kit::chip(Tone::Neutral, tr(bardo, Text::FollowOnTag), cx))
                    })
                    .when(clip.is_draft(), |row| {
                        row.child(kit::chip(
                            Tone::Info,
                            tr(bardo, Text::SceneClipDraftTag),
                            cx,
                        ))
                    })
                    .when(
                        clip.played_over(scene.duration()) > clip.recorded(),
                        |row| {
                            row.child(kit::chip(
                                Tone::Neutral,
                                tr(bardo, Text::SceneClipSlowed),
                                cx,
                            ))
                        },
                    )
                    .child(guide::info(
                        bardo,
                        ("pending-clip-info", index),
                        tr(bardo, Text::ScenePendingClipHint),
                        guide::refs::CLIPS_REVIEW,
                    )),
            )
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            ("play-pending-clip", index),
                            tr(bardo, Text::PlayClip),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.play_clip(&played, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            ("accept-scene-clip", index),
                            tr(bardo, Text::AcceptSceneClip),
                            kit::Lead::Decision,
                        )
                        .debug_selector(|| "accept-scene-clip".into())
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.accept_scene_clip(id, index)
                                });
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            ("reject-scene-clip", index),
                            tr(bardo, Text::RejectSceneClip),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.reject_scene_clip(id, index)
                                });
                            },
                        )),
                    ),
            );
        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::ClipReview),
                card,
                Some(&self.inspector_scroll),
            )
            .into_any_element(),
        )
    }

    /// Scene `index`'s clip part: how it moves, which model animates it,
    /// the clip being made or why it failed, its clip and its new clip.
    fn render_scene_clip(
        &self,
        index: usize,
        scene: &Scene,
        view: &SceneClipView,
        open: Option<SceneText>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editing = open == Some(SceneText::Motion);
        let motion: AnyElement = if editing {
            let name = tr(self.bardo.read(cx), Text::SceneMotionPrompt);
            self.render_prompt_editor(index, name, Some(Text::MotionPromptHint), cx)
        } else {
            v_flex()
                .gap_1()
                .child(kit::well(cx).text_caption().child(SharedString::from(
                    scene.motion_prompt().as_str().to_owned(),
                )))
                .children(self.real_person_note(scene.motion_prompt().as_str(), cx))
                .into_any_element()
        };
        let camera = self.render_scene_camera(index, scene, open, cx);
        let guide_part = self.render_scene_guide(index, cx);
        let models = self
            .scenes
            .as_ref()
            .map(|scenes| scenes.clips.models.clone())
            .unwrap_or_default();
        let channel_model = self
            .scenes
            .as_ref()
            .and_then(|scenes| scenes.clips.default_model.clone());
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();

        let motion_label = h_flex()
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .items_center()
            .child(
                div()
                    .min_w_0()
                    .text_caption()
                    .font_semibold()
                    .child(tr(bardo, Text::SceneMotionPrompt)),
            )
            .when(
                scene.own_motion_prompt().is_none() && scene.planned_motion().is_none(),
                |row| {
                    row.child(kit::chip(
                        Tone::Neutral,
                        tr(bardo, Text::SceneMotionFromImage),
                        cx,
                    ))
                },
            );

        // The model picker (#329): the channel's model, or a provider,
        // model, version and variant of its own. A model its provider
        // retired shows as the one that took its place.
        let own = scene.clip_model().map(|model| bardo.clip_model_now(model));
        let on_pick: crate::model_picker::OnModel = Rc::new(move |value, window, cx| {
            let _ = screen.update(cx, |this, cx| {
                this.scene_action(window, cx, |bardo, id| {
                    bardo.set_scene_clip_model(id, index, value)
                });
            });
        });
        // While a clip is being made its model can't change.
        let model_menu = crate::model_picker::ModelPicker::new(
            format!("scene-clip-model-{index}"),
            models
                .iter()
                .map(|model| (model.id.clone(), model.name.clone()))
                .collect(),
            own,
            on_pick,
        )
        .follow(
            Text::SceneClipModelChannel,
            channel_model.as_ref().map(|model| model.id.clone()),
        )
        .disabled(view.is_busy())
        .compact()
        .render(bardo, cx);
        // A clip paid for already is what *Animate* offers first (#297): no
        // price of a new one is said here.
        let paid = view.paid && !view.is_busy() && scene.pending_clip().is_none();
        let plan_note = view.seconds.map(|seconds| {
            let seconds = seconds.to_string();
            let draft_resolution = (view.step == ClipStep::Draft)
                .then(|| view.model.as_ref().and_then(|model| model.draft.as_ref()))
                .flatten()
                .map(|tier| tier.resolution);
            let text = match (view.price, draft_resolution) {
                _ if paid => bardo.text_with(
                    match view.draft_final_price {
                        Some(_) => Text::SceneClipPlanPaidDraft,
                        None => Text::SceneClipPlanPaid,
                    },
                    &[
                        ("seconds", &seconds),
                        (
                            "final",
                            &view
                                .draft_final_price
                                .map_or_else(String::new, |price| bardo.money(price)),
                        ),
                    ],
                ),
                (Some(price), Some(resolution)) => bardo.text_with(
                    Text::SceneClipPlanDraft,
                    &[
                        ("seconds", &seconds),
                        ("resolution", resolution),
                        ("price", &bardo.money(price)),
                        (
                            "final",
                            &view
                                .draft_final_price
                                .map_or_else(|| "—".to_owned(), |price| bardo.money(price)),
                        ),
                        (
                            "full",
                            &view
                                .full_price
                                .map_or_else(|| "—".to_owned(), |full| bardo.money(full)),
                        ),
                    ],
                ),
                // Its price is in the button (#875).
                (Some(_), None) => bardo.text_with(Text::SceneClipPlan, &[("seconds", &seconds)]),
                (None, _) => bardo.text_with(Text::SceneClipPlanUnpriced, &[("seconds", &seconds)]),
            };
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(text))
        });
        // What the buttons say: a clip paid for already is asked about
        // first, and an extension's price is the most it may be (#494).
        let next_price = (view.price.filter(|_| !paid))
            .map(|price| amount_price(bardo, price, view.price_up_to));
        let full_price = view
            .full_price
            .map(|price| amount_price(bardo, price, false));
        let paid_note = paid.then(|| {
            kit::notice(Tone::Info, tr(bardo, Text::SceneClipPaidNext), cx).text_caption()
        });
        // The check that follows the clip by itself (#792) is paid for
        // besides: its price is no part of the clip's.
        let check_note = (view.seconds.is_some() && !view.is_busy())
            .then_some(self.scenes.as_ref())
            .flatten()
            .and_then(|scenes| scenes.clips.check.as_ref())
            .filter(|check| !check.is_partial())
            .map(|check| {
                let price = bardo.money(check.total());
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(
                        bardo.text_with(Text::ClipReviewAdds, &[("price", &price)]),
                    ))
            });
        // Its picture has a serious note of the picture check open (#791):
        // said before the clip is paid for, and it holds nothing back.
        let serious_note = (!view.is_busy() && scene.pending_clip().is_none())
            .then_some(self.scenes.as_ref())
            .flatten()
            .filter(|scenes| scenes.reviews.serious().contains(&index))
            .map(|_| {
                kit::notice(Tone::Warning, tr(bardo, Text::PictureReviewBeforeClip), cx)
                    .text_caption()
            });
        // A clip asked for shorter than the scene says so on a line of its
        // own, with why behind the ⓘ.
        let slowed_note = (view.seconds.is_some() && view.stretched).then(|| {
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::SceneClipSlowedNext)),
                )
                .child(guide::info(
                    bardo,
                    ("next-clip-slowed-info", index),
                    tr(bardo, Text::SceneClipSlowedHint),
                    guide::refs::CLIPS_STRETCH,
                ))
        });
        let model_gone = view.model.is_none().then(|| {
            kit::notice(Tone::Warning, tr(bardo, Text::SceneClipModelGone), cx).text_caption()
        });
        // Its provider retired the scene's model: say which one runs.
        let model_replaced = view
            .replaces
            .as_ref()
            .zip(view.model.as_ref())
            .map(|(old, new)| {
                let text = bardo.text_with(
                    Text::SceneClipModelReplaced,
                    &[("old", old), ("new", &new.name.to_string())],
                );
                kit::notice(Tone::Info, SharedString::from(text), cx).text_caption()
            });

        // *Start from the previous scene* (#446): offered on a drawn scene
        // after one with a picture whose frame may go to a video model; a
        // switch already on stays to be turned off.
        let follow = &view.follow_on;
        let follow_on = (follow.offered || follow.on || follow.refused.is_some()).then(|| {
            let busy = view.is_busy();
            let switch = h_flex()
                .gap_1()
                .flex_wrap()
                .items_center()
                .child(
                    kit::checkbox(
                        ("scene-follow-on", index),
                        tr(bardo, Text::FollowOnLabel),
                        follow.on,
                    )
                    .disabled(busy || (!follow.on && !follow.offered))
                    .on_click(cx.listener(
                        move |this, checked: &bool, window, cx| {
                            let on = *checked;
                            this.scene_action(window, cx, |bardo, id| {
                                bardo.set_scene_follow_on(id, index, on)
                            });
                        },
                    )),
                )
                .child(guide::info(
                    bardo,
                    ("scene-follow-on-info", index),
                    tr(bardo, Text::FollowOnHint),
                    guide::refs::CLIPS_FOLLOW_ON,
                ))
                .when(follow.suggested, |row| {
                    row.child(kit::chip(
                        Tone::Neutral,
                        tr(bardo, Text::FollowOnSuggested),
                        cx,
                    ))
                });
            let ends = (follow.on && follow.ends_offered).then(|| {
                h_flex()
                    .gap_1()
                    .items_center()
                    .pl_4()
                    .child(
                        kit::checkbox(
                            ("scene-follow-on-ends", index),
                            tr(bardo, Text::FollowOnEnds),
                            follow.ends_on_image,
                        )
                        .disabled(busy)
                        .on_click(cx.listener(
                            move |this, checked: &bool, window, cx| {
                                let on = *checked;
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.set_scene_ends_on_image(id, index, on)
                                });
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        ("scene-follow-on-ends-info", index),
                        tr(bardo, Text::FollowOnEndsHint),
                        guide::refs::CLIPS_FOLLOW_ON,
                    ))
            });
            // With a model that extends clips (#494).
            let extends = (follow.on && follow.extends_offered).then(|| {
                h_flex()
                    .gap_1()
                    .items_center()
                    .pl_4()
                    .child(
                        kit::checkbox(
                            ("scene-follow-on-extends", index),
                            tr(bardo, Text::FollowOnExtends),
                            follow.extends_before,
                        )
                        .disabled(busy)
                        .on_click(cx.listener(
                            move |this, checked: &bool, window, cx| {
                                let on = *checked;
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.set_scene_extends_before(id, index, on)
                                });
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        ("scene-follow-on-extends-info", index),
                        tr(bardo, Text::FollowOnExtendsHint),
                        guide::refs::CLIPS_FOLLOW_ON,
                    ))
            });
            // On, but there is no clip to go on from yet (#494).
            let extends_nothing = follow.extends_nothing.then(|| {
                div()
                    .pl_4()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(bardo, Text::FollowOnExtendsNothing))
            });
            // On, but it can't be made now: say why, so it can be turned
            // off.
            let refused = match follow.refused {
                Some(why) => Some(Text::FollowOnRefused(why)),
                None if follow.on && !follow.offered => Some(Text::FollowOnNoStart),
                None => None,
            }
            .map(|text| kit::said(Tone::Info, text, bardo, cx).text_caption());
            kit::anchor_in(
                TourAnchor::Control(Control::ClipFollowOn),
                v_flex()
                    .gap_1()
                    .child(switch)
                    .children(ends)
                    .children(extends)
                    .children(extends_nothing)
                    .children(refused),
                Some(&self.inspector_scroll),
            )
        });

        let state: Option<AnyElement> = if view.is_busy() {
            Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_caption().child(tr(bardo, Text::SceneAnimating)))
                    .into_any_element(),
            )
        } else {
            scene.clip_failure().map(|kind| {
                let detail = view
                    .job
                    .as_ref()
                    .filter(|job| job.state() == JobState::Failed)
                    .and_then(|job| job.failure())
                    .map(|failure| failure.detail.clone());
                h_flex()
                    .gap_1()
                    .child(
                        kit::notice(
                            Tone::Danger,
                            format!(
                                "{} {}",
                                bardo.text(Text::SceneClipFailed),
                                bardo.text(Text::JobFailureKindName(kind))
                            ),
                            cx,
                        )
                        .text_caption(),
                    )
                    .children(detail.map(|detail| {
                        kit::details(
                            ("scene-clip-failure-details", index),
                            tr(bardo, Text::Details),
                            vec![SharedString::from(detail)],
                        )
                    }))
                    .into_any_element()
            })
        };

        let actions = open.is_none().then(|| {
            kit::buttons()
                .child(kit::line_start(
                    kit::button(
                        ("edit-motion-prompt", index),
                        tr(bardo, Text::EditMotionPrompt),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.show_scene_field(index, SceneText::Motion, window, cx)
                        },
                    )),
                ))
                .when(
                    !view.is_busy() && view.model.is_some() && scene.pending_clip().is_none(),
                    |row| {
                        row.child(
                            kit::paid(
                                ("animate-scene", index),
                                tr(
                                    bardo,
                                    if view.step == ClipStep::Draft {
                                        Text::AnimateSceneDraft
                                    } else if scene.clip().is_some() {
                                        Text::AnimateSceneAgain
                                    } else {
                                        Text::AnimateScene
                                    },
                                ),
                                kit::Rank::Secondary,
                                next_price.clone(),
                            )
                            .held(self.held_for(SceneAction::Animate(index), cx))
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.animate(SceneAction::Animate(index), window, cx);
                                },
                            )),
                        )
                    },
                )
                // With drafts on, a full clip is still there, and says it is
                // a new generation (#604).
                .when(
                    view.step == ClipStep::Draft
                        && !view.is_busy()
                        && scene.pending_clip().is_none(),
                    |row| {
                        row.child(
                            kit::paid(
                                ("animate-scene-full", index),
                                tr(bardo, Text::AnimateSceneFull),
                                kit::Rank::Quiet,
                                full_price.clone(),
                            )
                            .held(self.held_for(SceneAction::AnimateFull(index), cx))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.animate(SceneAction::AnimateFull(index), window, cx);
                            }))
                            .mark(guide::info(
                                bardo,
                                ("animate-scene-full-info", index),
                                tr(bardo, Text::AnimateSceneFullHint),
                                guide::refs::CLIPS_DRAFTS,
                            )),
                        )
                    },
                )
        });

        let final_offer = view.final_offer.clone();
        // A pointer about drafts lights *Make the final* where there is one,
        // else what animates the scene.
        let makes_final = final_offer.is_some() && scene.pending_clip().is_none();
        let record = |clip: &SceneClip| clip_record(bardo, &models, clip);
        // Tagged only while it plays slowed: a scene that shrank to the
        // clip's own length plays it at its own speed.
        let plays_slowed = |clip: &SceneClip| clip.played_over(scene.duration()) > clip.recorded();
        let current = scene.clip().map(|clip| {
            let played = clip.clone();
            h_flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(kit::fact(&crate::parts::Fact::new(record(clip)), cx))
                .children(clip_references(bardo, ("clip-references", index), clip))
                .when(plays_slowed(clip), |row| {
                    row.child(kit::chip(
                        Tone::Neutral,
                        tr(bardo, Text::SceneClipSlowed),
                        cx,
                    ))
                })
                .when(clip.follows.is_some(), |row| {
                    row.child(kit::chip(Tone::Neutral, tr(bardo, Text::FollowOnTag), cx))
                })
                .when(clip.is_draft(), |row| {
                    row.child(kit::chip(
                        Tone::Info,
                        tr(bardo, Text::SceneClipDraftTag),
                        cx,
                    ))
                })
                .when_some(final_offer.clone(), |row, offer| {
                    if offer.unavailable {
                        row.child(kit::chip(
                            Tone::Warning,
                            tr(bardo, Text::FinalUnavailable),
                            cx,
                        ))
                    } else if offer.expired {
                        row.child(kit::chip(Tone::Warning, tr(bardo, Text::DraftExpired), cx))
                    } else {
                        let price = offer.price.map(|price| amount_price(bardo, price, false));
                        let info = guide::info(
                            bardo,
                            ("make-scene-final-info", index),
                            tr(
                                bardo,
                                match offer.way {
                                    DraftFinal::Finishes => Text::FinalFinishesHint,
                                    DraftFinal::Upscale => Text::FinalUpscaleHint,
                                },
                            ),
                            guide::refs::CLIPS_DRAFTS,
                        );
                        if view.is_busy() || scene.pending_clip().is_some() {
                            row.child(info)
                        } else {
                            row.child(
                                kit::paid(
                                    ("make-scene-final", index),
                                    tr(bardo, Text::MakeFinal),
                                    kit::Rank::Secondary,
                                    price,
                                )
                                .held(self.held(cx))
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.run_scene(
                                        SceneAction::Finish(index),
                                        BudgetConsent::Ask,
                                        window,
                                        cx,
                                    );
                                }))
                                .mark(info),
                            )
                        }
                    }
                })
                .when(scene.is_clip_stale(), |row| {
                    row.child(kit::chip(
                        Tone::Warning,
                        tr(bardo, Text::SceneClipStale),
                        cx,
                    ))
                })
                .when(follow.before_pending, |row| {
                    row.child(kit::chip(
                        Tone::Info,
                        tr(bardo, Text::FollowOnBeforePending),
                        cx,
                    ))
                })
                .when(
                    follow.stale && !follow.before_pending && !scene.is_clip_stale(),
                    |row| {
                        row.child(kit::chip(Tone::Warning, tr(bardo, Text::FollowOnStale), cx))
                            .child(guide::info(
                                bardo,
                                ("scene-follow-on-stale-info", index),
                                tr(bardo, Text::FollowOnStaleHint),
                                guide::refs::CLIPS_FOLLOW_ON,
                            ))
                    },
                )
                .child(
                    kit::button(
                        ("play-scene-clip", index),
                        tr(bardo, Text::PlayClip),
                        kit::Rank::Quiet,
                    )
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.play_clip(&played, cx)),
                    ),
                )
                .when(!view.is_busy(), |row| {
                    row.child(
                        kit::button(
                            ("use-scene-still", index),
                            tr(bardo, Text::UseSceneStill),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.use_scene_still(id, index)
                                });
                            },
                        )),
                    )
                })
        });

        let scroll = Some(&self.inspector_scroll);
        // Checking a clip waits for every job of the stage (#279).
        let stage_busy = self
            .scenes
            .as_ref()
            .is_none_or(|scenes| scenes.is_busy() || scenes.is_animating());
        // The product in use (#279): its clip plays in the cut once the
        // user checked the product stays as it is.
        let product = (scene.shows_product_in_use() && scene.clip().is_some())
            .then_some(())
            .filter(|()| scene.clip_checked() || scene.may_check_clip())
            .map(|()| {
                if scene.clip_checked() {
                    return h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            Icon::new(Lucide::ShieldCheck)
                                .xsmall()
                                .text_color(cx.theme().success),
                        )
                        .child(muted(cx, tr(bardo, Text::ClipProductCheckedNote)))
                        .into_any_element();
                }
                kit::anchor_in(
                    TourAnchor::Control(Control::ClipProductCheck),
                    v_flex()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().warning)
                        .child(
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(
                                    field_label(tr(bardo, Text::ClipProductCheckTitle)).min_w_0(),
                                )
                                .child(guide::info(
                                    bardo,
                                    ("clip-product-check-info", index),
                                    tr(bardo, Text::ClipProductCheckHint),
                                    guide::refs::CLIPS_PRODUCT_CHECK,
                                )),
                        )
                        .child(
                            h_flex().child(
                                kit::button(
                                    ("clip-product-matches", index),
                                    tr(bardo, Text::ClipProductMatches),
                                    kit::Rank::Secondary,
                                )
                                .disabled(stage_busy)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.scene_action(window, cx, |bardo, id| {
                                            bardo.check_product_clip(id, index)
                                        });
                                    },
                                )),
                            ),
                        ),
                    scroll,
                )
                .into_any_element()
            });
        // With a new one waiting, the review is that one's, in the lead.
        let review = current.map(|current| {
            if scene.pending_clip().is_some() {
                return current.into_any_element();
            }
            let review = kit::anchor_in(TourAnchor::Control(Control::ClipReview), current, scroll);
            if !makes_final {
                return review.into_any_element();
            }
            kit::anchor_in(TourAnchor::Control(Control::ClipDrafts), review, scroll)
                .into_any_element()
        });
        v_flex()
            .gap_2()
            .child(kit::anchor_in(
                TourAnchor::Control(Control::ClipMotion),
                v_flex()
                    .gap_2()
                    .child(motion_label)
                    .child(motion)
                    .child(camera),
                scroll,
            ))
            .children(guide_part.map(|part| {
                kit::anchor_in(TourAnchor::Control(Control::ClipMotionGuide), part, scroll)
            }))
            .child(
                h_flex()
                    .gap_x_2()
                    .flex_wrap()
                    .items_center()
                    .child(kit::anchor_in(
                        TourAnchor::Control(Control::ClipModel),
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_caption()
                                    .font_semibold()
                                    .child(tr(bardo, Text::SceneClipModel)),
                            )
                            .child(model_menu),
                        scroll,
                    ))
                    // A draft's plan is long: it wraps inside the panel.
                    .children(plan_note.map(|note| {
                        kit::anchor_in(TourAnchor::Control(Control::ClipCost), note, scroll)
                            .min_w_0()
                            .max_w_full()
                    })),
            )
            .children(paid_note)
            .children(check_note)
            .children(serious_note)
            .children(slowed_note)
            .children(follow_on)
            .children(model_gone)
            .children(model_replaced)
            .children(state)
            .children(actions.map(|actions| {
                match makes_final {
                    true => actions.into_any_element(),
                    false => {
                        kit::anchor_in(TourAnchor::Control(Control::ClipDrafts), actions, scroll)
                            .into_any_element()
                    }
                }
            }))
            .children(review)
            .children(product)
            .into_any_element()
    }
}

/// How the inspector frames a scene's picture: in the video's shape,
/// alone or as one of the two of a review.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    upright: bool,
    /// One of two side by side: it takes its column's width.
    paired: bool,
    /// How high an upright picture alone stands.
    height: f32,
}

impl Frame {
    /// A picture on its own.
    pub(crate) fn alone(upright: bool) -> Self {
        Self {
            upright,
            paired: false,
            height: UPRIGHT_PICTURE,
        }
    }

    /// A form's sample of a channel's graphics (#504): larger, as its small
    /// texts are there to be read.
    pub(crate) fn sample(upright: bool) -> Self {
        Self {
            height: UPRIGHT_SAMPLE,
            ..Self::alone(upright)
        }
    }

    pub(super) fn is_upright(&self) -> bool {
        self.upright
    }
}

/// Whether what scene `index` has to review is a version of its custom
/// page, and not a new picture.
fn waits_as_custom(view: &ScenesView, index: usize) -> bool {
    let scene = view.plan.as_ref().and_then(|plan| plan.scenes().get(index));
    scene.is_some_and(|scene| {
        (scene.custom_scene()).is_some_and(|custom| custom.waiting().is_some())
            && (scene.is_custom_scene() || scene.pending().is_none())
    })
}

/// How high an upright picture stands alone in the inspector: a picture
/// shown for review, which keeps its px.
const UPRIGHT_PICTURE: f32 = 246.;

/// How high the upright sample of a channel's graphics stands: beside the
/// four choices it is drawn from.
const UPRIGHT_SAMPLE: f32 = 392.;

/// A scene's image filling a frame in the video's shape, or the frame
/// saying there is none.
fn scene_picture(bardo: &Bardo, image: Option<&SceneImage>, frame: Frame, cx: &App) -> AnyElement {
    picture_frame(
        bardo,
        image.map(|image| bardo.scene_image_path(image)),
        ObjectFit::Cover,
        frame,
        cx,
    )
}

/// How the picture of `scene` fills its slot in a list: what Bardo made is
/// shown whole, since its product or its text is the point of it.
pub(super) fn picture_fit(scene: &Scene) -> ObjectFit {
    if scene.is_undrawn() && !scene.is_found() {
        ObjectFit::Contain
    } else {
        ObjectFit::Cover
    }
}

/// The picture a scene shows (`ProjectsScreen::standing_picture`), or the
/// frame saying what it lacks.
fn shown_picture(
    bardo: &Bardo,
    scene: &Scene,
    path: Option<PathBuf>,
    frame: Frame,
    cx: &App,
) -> AnyElement {
    // Found media is shown whole too, where it is looked at.
    let fit = if scene.is_found() {
        ObjectFit::Contain
    } else {
        picture_fit(scene)
    };
    if scene.is_custom_scene() {
        // What it lacks is a clip.
        let picture = path.map(|path| framed(path, fit, frame.upright).into_any_element());
        return framed_picture(picture, tr(bardo, Text::CustomNoClip), frame, cx);
    }
    if scene.is_three_d_scene() {
        let picture = path.map(|path| framed(path, fit, frame.upright).into_any_element());
        return framed_picture(picture, tr(bardo, Text::ThreeDNoClip), frame, cx);
    }
    picture_frame(bardo, path, fit, frame, cx)
}

/// The picture at `path` in a 16:9 frame. Shown whole (`Contain`), it
/// takes the frame's shape itself: an image element otherwise takes its
/// picture's own shape, and a tall picture would grow past the frame and
/// be cut instead of fitted.
pub(super) fn framed(path: PathBuf, fit: ObjectFit, upright: bool) -> gpui_kit::Img {
    let whole = matches!(fit, ObjectFit::Contain);
    let picture = img(path).size_full().object_fit(fit);
    if whole {
        picture.aspect_ratio(shape(upright))
    } else {
        picture
    }
}

/// The width of the video's frame over its height: 9:16 upright, 16:9
/// wide.
fn shape(upright: bool) -> f32 {
    if upright { 9. / 16. } else { 16. / 9. }
}

/// A picture of a scene in the inspector's frame, or the frame saying
/// there is none yet. A wide frame, and either of a pair, takes the
/// width it is given; an upright one alone stands at its own height, so
/// it never pushes what follows out of the inspector.
fn picture_frame(
    bardo: &Bardo,
    path: Option<PathBuf>,
    fit: ObjectFit,
    frame: Frame,
    cx: &App,
) -> AnyElement {
    let picture = path.map(|path| framed(path, fit, frame.upright).into_any_element());
    framed_picture(picture, tr(bardo, Text::SceneNoImage), frame, cx)
}

/// `picture` in the inspector's frame, or the frame saying `none` while
/// there is no picture: see [`picture_frame`].
pub(crate) fn framed_picture(
    picture: Option<AnyElement>,
    none: SharedString,
    frame: Frame,
    cx: &App,
) -> AnyElement {
    let t = look(cx).tokens;
    // Never shrunk: in an inspector taller than its panel, the picture
    // would give all its height to the text under it.
    let framed_box = div()
        .flex_none()
        .aspect_ratio(shape(frame.upright))
        .rounded(t.radius)
        .overflow_hidden()
        .bg(t.sunken)
        .map(|framed| {
            if frame.upright && !frame.paired {
                framed.h(kit::fixed(frame.height))
            } else {
                framed.w_full()
            }
        });
    let framed_box = match picture {
        Some(picture) => framed_box.child(picture),
        None => framed_box
            .flex()
            .items_center()
            .justify_center()
            .p_2()
            .text_caption()
            .text_color(t.text2)
            // In a narrow frame the words wrap, never past its sides.
            .child(div().min_w_0().text_center().child(none)),
    };
    // An upright picture alone starts at the section's start.
    h_flex().child(framed_box).into_any_element()
}

/// Whether a scene's picture or clip is composed by Bardo, not drawn: a
/// product shot, an end card or a composed scene (#473).
fn composes(scene: &Scene) -> bool {
    scene.shows_composed_shot() || scene.is_undrawn()
}

/// The state of a scene whose picture or clip has notes of its check open
/// (#791, #792).
fn to_look_at(bardo: &Bardo, serious: bool) -> State {
    let tone = if serious { Tone::Warning } else { Tone::Info };
    State::toned(tone, tr(bardo, Text::PictureReviewToLookAt))
}

/// A scene's state at a stage in a word, "Ready" when nothing is left.
fn state_word(bardo: &Bardo, state: SceneState, composed: bool, cx: &App) -> AnyElement {
    let state = scene_state(bardo, state, composed)
        .unwrap_or_else(|| State::quiet(tr(bardo, Text::SceneStateDone)));
    kit::state(&state, cx).into_any_element()
}

/// A scene's state in a word, `None` when nothing is left: what waits
/// on the user (a picture to review, a product to check) and what is
/// being made have the info dot, a failure the danger one, and what is
/// still to make is said plainly. The picture of a `composed` scene is
/// composed, not drawn (#278).
fn scene_state(bardo: &Bardo, state: SceneState, composed: bool) -> Option<State> {
    let (tone, text) = match state {
        SceneState::Done => return None,
        SceneState::ToDraw if composed => (None, Text::SceneCardToCompose),
        SceneState::ToDraw => (None, Text::SceneCardToDraw),
        SceneState::ToAnimate => (None, Text::SceneCardToAnimate),
        SceneState::Animating => (Some(Tone::Info), Text::SceneCardAnimating),
        SceneState::Drawing => (Some(Tone::Info), Text::ThreeDStateDrawing),
        SceneState::Review => (Some(Tone::Info), Text::SceneCardReview),
        SceneState::Failed => (Some(Tone::Danger), Text::SceneCardFailed),
        SceneState::CheckProduct => (Some(Tone::Warning), Text::ProductToCheckTag),
    };
    let word = tr(bardo, text);
    Some(match tone {
        Some(tone) => State::toned(tone, word),
        None => State::to_do(word),
    })
}

/// A small label over a field of the inspector.
pub(super) fn field_label(text: SharedString) -> gpui_kit::Div {
    div().text_caption().font_semibold().child(text)
}

/// A clip's length and model, the model named as people call it while it
/// is still offered.
fn clip_record(bardo: &Bardo, models: &[ClipModel], clip: &SceneClip) -> SharedString {
    // A draft records its tier's id and a final its finishing model's
    // (#604): both name the model the user picked, a draft at the
    // resolution it was made at.
    let made_by = |model: &&ClipModel| {
        model.id.model() == clip.generation.model
            || model.draft.as_ref().is_some_and(|tier| {
                tier.model.model() == clip.generation.model
                    || tier.final_model.model() == clip.generation.model
            })
    };
    let model = models.iter().find(made_by).map_or_else(
        || clip.generation.model.clone(),
        |model| match &model.draft {
            Some(tier) if tier.model.model() == clip.generation.model => {
                model.name.at_resolution(tier.resolution).to_string()
            }
            _ => model.name.to_string(),
        },
    );
    SharedString::from(bardo.text_with(
        Text::SceneClipRecord,
        &[("seconds", &clip.seconds.to_string()), ("model", &model)],
    ))
}

/// What a clip's references were (#605): the ones sent with their jobs,
/// and the ones left out with why; `None` for a clip that had none.
fn clip_references(
    bardo: &Bardo,
    id: impl Into<ElementId>,
    clip: &SceneClip,
) -> Option<AnyElement> {
    use bardo_app::bardo_domain::{ClipReferenceJob as Job, ReferenceLeftOut as Why};
    let notes = bardo_app::bardo_domain::reference_notes_in(&clip.generation.instructions);
    if notes.is_empty() {
        return None;
    }
    let job_text = |job: Job| match job {
        Job::Opening => Text::ClipReferenceJobOpening,
        Job::Person => Text::ClipReferenceJobPerson,
        Job::PersonSheet => Text::ClipReferenceJobPersonSheet,
        Job::Product => Text::ClipReferenceJobProduct,
        Job::Place => Text::ClipReferenceJobPlace,
        Job::Object => Text::ClipReferenceJobObject,
    };
    let why_text = |why: Option<Why>| match why {
        Some(Why::NotTaken) => Text::ClipReferenceWhyNotTaken,
        Some(Why::ExactFrames) => Text::ClipReferenceWhyExactFrames,
        Some(Why::OverLimit) => Text::ClipReferenceWhyOverLimit,
        Some(Why::Unreadable) => Text::ClipReferenceWhyUnreadable,
        None => Text::ClipReferenceWhyUnknown,
    };
    let sent = notes.sent.iter().enumerate().map(|(index, (job, name))| {
        let name = match job {
            Job::Opening => bardo.text(Text::ClipReferenceOpening).into_owned(),
            _ => name.clone(),
        };
        SharedString::from(bardo.text_with(
            Text::ClipReferenceSent,
            &[
                ("number", &(index + 1).to_string()),
                ("name", &name),
                ("job", bardo.text(job_text(*job)).as_ref()),
            ],
        ))
    });
    let left_out = notes.left_out.iter().map(|(name, why)| {
        SharedString::from(bardo.text_with(
            Text::ClipReferenceLeftOut,
            &[("name", name), ("why", bardo.text(why_text(*why)).as_ref())],
        ))
    });
    Some(
        kit::details(
            id,
            tr(bardo, Text::ClipReferences),
            sent.chain(left_out).collect(),
        )
        .into_any_element(),
    )
}

/// What Scenes says of a recurring member of each kind (#361): a person's
/// portrait, or an object's picture.
struct MemberTexts {
    title: Text,
    hint: Text,
    info_id: &'static str,
    guide: bardo_app::GuideRef,
    later: Text,
    edit: Text,
    redraw: Text,
    failed: Text,
    described_only: Text,
    described_only_hint: Text,
    draw_without: Text,
    use_picture: Text,
    save_hint: Text,
}

impl MemberTexts {
    fn of(kind: CastKind) -> Self {
        match kind {
            CastKind::Person => Self {
                title: Text::SceneCast,
                hint: Text::SceneCastHint,
                info_id: "scene-cast-info",
                guide: guide::refs::SCENES_CAST,
                later: Text::CastPortraitLater,
                edit: Text::EditCastDescription,
                redraw: Text::RedrawCastPortrait,
                failed: Text::CastPortraitFailed,
                described_only: Text::CastDescribedOnly,
                described_only_hint: Text::CastDescribedOnlyHint,
                draw_without: Text::CastDrawWithoutPortrait,
                use_picture: Text::CastUsePortrait,
                save_hint: Text::CastSaveHint,
            },
            CastKind::Object => Self {
                title: Text::SceneProps,
                hint: Text::ScenePropsHint,
                info_id: "scene-props-info",
                guide: guide::refs::SCENES_PROPS,
                later: Text::PropPictureLater,
                edit: Text::EditPropDescription,
                redraw: Text::RedrawPropPicture,
                failed: Text::PropPictureFailed,
                described_only: Text::PropDescribedOnly,
                described_only_hint: Text::PropDescribedOnlyHint,
                draw_without: Text::PropDrawWithoutPicture,
                use_picture: Text::PropUsePicture,
                save_hint: Text::PropSaveHint,
            },
        }
    }
}

/// Why a shot of a guide cannot be fixed on its own (#645).
fn shot_refusal_text(refused: ShotFixRefused) -> Text {
    match refused {
        ShotFixRefused::OneShot => Text::MotionGuideShotOneShot,
        ShotFixRefused::NotApproved => Text::MotionGuideShotNotApproved,
        ShotFixRefused::NoClip => Text::MotionGuideShotNoClip,
        ShotFixRefused::Draft => Text::MotionGuideShotDraft,
        ShotFixRefused::Stretched => Text::MotionGuideShotStretched,
        ShotFixRefused::ModelTakesNone => Text::MotionGuideModelTakesNone,
        ShotFixRefused::NoFrames => Text::MotionGuideShotNoFrames,
        ShotFixRefused::Length => Text::MotionGuideShotLength,
        ShotFixRefused::PastClip => Text::MotionGuideShotPastClip,
    }
}
