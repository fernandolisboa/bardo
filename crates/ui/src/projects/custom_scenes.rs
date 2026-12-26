//! Custom scenes on the Scenes stage (#742, ADR-0066): what a scene must
//! show and what writing it costs, its clip with who wrote it, what the
//! free checks and the numbers say, a change asked for in the user's own
//! words, and every decision a writing leaves: going on, choosing between
//! two versions, using an attempt, filming with the new words.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    ChangeOf, CodeAuthor, CodeFinding, CustomScene, CustomState, Job, JobId, JobState,
    NotFilmedWhy, NumberOrigin, PageVersion, Scene, SceneKind, ScenePlanId, SceneSubject,
    StoredCustomScene, SubjectError, VideoProjectId, WritingStep, WritingStop,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, CustomHold, CustomOrder, CustomSceneError, CustomSceneView,
    GuidePlace, SettingsTab, Stage, Text, TourAnchor, WritingEstimate, model_name, scene_states,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Entity, ObjectFit, SharedString, Window,
    div,
};

use super::scenes::{Frame, SceneAction, framed, framed_picture};
use super::{ProjectsScreen, composed_scenes};
use crate::guide;
use crate::kit::{self, TextRoles as _, Tone};
use crate::miniatures::MiniatureLoader;
use crate::parts::{Action, InspectorSection, State};
use crate::shell::tr;
use crate::spend::written_and_checked_note;

/// How high the page's text stands before it scrolls, in px at 100%.
const PAGE_TEXT: f32 = 320.;

/// What the inspector holds open of the custom scene it shows.
pub(super) struct CustomForm {
    index: usize,
    plan: ScenePlanId,
    /// What the scene keeps as its subject; `None` for a scene that is not
    /// custom yet, which *Write it* and *Save for later* make so.
    kept: Option<String>,
    subject: Entity<TextareaState>,
    /// *Write from scratch* was pressed: the subject is a field again.
    rewriting: bool,
    /// The change being asked for, and of which version.
    change: Option<(ChangeOf, Entity<TextareaState>)>,
    /// What is wrong with the field last sent.
    wrong: Option<Text>,
    page_open: bool,
    copied: bool,
    /// The field just opened, still to be scrolled into view.
    reveal: Rc<Cell<bool>>,
}

impl CustomForm {
    fn new(
        index: usize,
        plan: ScenePlanId,
        kept: Option<String>,
        window: &mut Window,
        cx: &mut Context<ProjectsScreen>,
    ) -> Self {
        let subject = area(kept.clone().unwrap_or_default(), window, cx);
        Self {
            index,
            plan,
            kept,
            subject,
            rewriting: false,
            change: None,
            wrong: None,
            page_open: false,
            copied: false,
            reveal: Rc::default(),
        }
    }

    /// Whether its scene is not custom yet.
    fn is_new(&self) -> bool {
        self.kept.is_none()
    }

    /// Whether the user typed something it does not keep.
    fn touched(&self, cx: &App) -> bool {
        self.change.is_some()
            || self.subject.read(cx).value().trim() != self.kept.as_deref().unwrap_or_default()
    }
}

fn area(
    text: String,
    window: &mut Window,
    cx: &mut Context<ProjectsScreen>,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 10)
            .default_value(text)
    })
}

/// A moment of a clip where what it draws has arrived.
fn settled(length: Duration) -> Duration {
    length * 4 / 5
}

/// The name of the model that wrote or checked a page.
fn author(author: &CodeAuthor) -> String {
    model_name(&author.model).to_owned()
}

impl ProjectsScreen {
    pub(super) fn custom_frames(&mut self) -> &mut MiniatureLoader {
        &mut self.custom_frames
    }

    /// Keeps what the inspector holds open on the scene it shows, has the
    /// frames of the custom clips made, and has the computer's browsers
    /// tested once, hidden and free, where a scene could be custom.
    pub(super) fn prepare_custom_form(
        &mut self,
        stage: Stage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.want_custom_frames(cx);
        if stage != Stage::Scenes {
            return;
        }
        let shown = self.scenes.as_ref().and_then(|view| {
            let plan = view.plan.as_ref()?;
            let index = self.shown_scene_index(&scene_states(view, stage))?;
            let scene = plan.scenes().get(index)?;
            let kept = scene.custom_scene().map(|kept| kept.subject().to_owned());
            Some((
                (index, plan.id),
                kept,
                scene.is_custom_scene(),
                view.project.is_ad(),
            ))
        });
        let Some(((index, plan), kept, custom, ad)) = shown else {
            self.custom_form = None;
            return;
        };
        if !ad {
            crate::browsers::test_once(&self.bardo, cx);
        }
        let form = self
            .custom_form
            .as_ref()
            .filter(|form| form.index == index && form.plan == plan);
        let keep = form.is_some_and(|form| match &kept {
            Some(_) if form.is_new() => false,
            Some(_) => form.kept == kept || form.touched(cx),
            None => form.is_new() && !custom,
        });
        if !keep {
            self.custom_form =
                kept.map(|kept| CustomForm::new(index, plan, Some(kept), window, cx));
        }
    }

    fn want_custom_frames(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.scenes.as_ref() else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let frames: Vec<(PathBuf, Duration)> = (view.plan.iter())
            .flat_map(|plan| plan.scenes())
            .flat_map(|scene| {
                [ChangeOf::InUse, ChangeOf::Waiting]
                    .into_iter()
                    .filter_map(|of| custom_frame(bardo, view.project.id, scene, of))
            })
            .collect();
        let bardo = self.bardo.clone();
        self.custom_frames
            .want_frames(frames, &bardo, Self::custom_frames, cx);
    }

    /// The frame that stands for the clip of a version of custom `scene`,
    /// once it is made.
    pub(super) fn custom_picture(&self, scene: &Scene, of: ChangeOf, cx: &App) -> Option<PathBuf> {
        let project = self.scenes.as_ref()?.project.id;
        let (clip, at) = custom_frame(self.bardo.read(cx), project, scene, of)?;
        self.custom_frames.ready_at(Some(&clip), at)
    }

    /// Whether *Custom* was picked on scene `index`, which is not one yet.
    pub(super) fn custom_form_open(&self, index: usize) -> bool {
        self.custom_form
            .as_ref()
            .is_some_and(|form| form.index == index && form.is_new())
    }

    /// Whether the inspector shows scene `index` as a custom one: it is one,
    /// and no other kind is being made of it, or *Custom* was just picked.
    pub(super) fn shows_custom(&self, index: usize, scene: &Scene) -> bool {
        self.custom_form_open(index) || (scene.is_custom_scene() && !self.composed_form_open(index))
    }

    /// Another kind was picked for scene `index`: a new form on it closes.
    pub(super) fn close_new_custom_form(&mut self, index: usize) {
        if self.custom_form_open(index) {
            self.custom_form = None;
        }
    }

    /// Why no custom scene can be written or filmed now, if so.
    fn no_browser(&self, cx: &App) -> Option<Text> {
        crate::browsers::standing(self.bardo.read(cx).film_room().standing())
    }

    /// Why a paid writing is held back.
    fn writing_held(&self, cx: &App) -> Option<SharedString> {
        self.held(cx)
            .or_else(|| Some(tr(self.bardo.read(cx), self.no_browser(cx)?)))
    }

    /// *Custom* among what a scene shows, and under it why it is off.
    pub(super) fn custom_choice(
        &self,
        index: usize,
        scene: &Scene,
        locked: bool,
        cx: &Context<Self>,
    ) -> (Button, Option<AnyElement>) {
        let bardo = self.bardo.read(cx);
        let selected = self.shows_custom(index, scene);
        let keeps = scene.custom().is_some();
        // One made already comes back whatever the browsers do.
        let off = self.no_browser(cx).filter(|_| !selected && !keeps);
        let button = kit::button(
            ("scene-shows-custom", index),
            tr(bardo, Text::SceneKindName(SceneKind::Custom)),
            kit::Rank::Secondary,
        )
        .selected(selected)
        .disabled(off.is_some() || (locked && !selected))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            if selected {
                return;
            }
            this.close_new_composed_form(index, cx);
            if keeps {
                this.custom_action(window, cx, |bardo, id| bardo.turn_custom(id, index));
            } else {
                this.open_new_custom_form(index, window, cx);
            }
        }));
        let why = off.map(|why| self.browser_note(index, why, cx));
        (button, why)
    }

    /// Why nothing can be filmed, with the way to the browsers once they
    /// were tested.
    fn browser_note(&self, index: usize, why: Text, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let note = v_flex()
            .gap_1()
            .items_start()
            .child(kit::field_note(tr(bardo, why), cx));
        if why == Text::CustomBrowserTesting {
            return note.into_any_element();
        }
        note.child(kit::line_start(
            kit::button(
                ("custom-browsers", index),
                tr(bardo, Text::CustomBrowserOpen),
                kit::Rank::Quiet,
            )
            .on_click(|_, window, cx| {
                guide::go(GuidePlace::Settings(SettingsTab::CustomScenes), window, cx)
            }),
        ))
        .into_any_element()
    }

    fn open_new_custom_form(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let plan = self.scenes.as_ref().and_then(|view| view.plan.as_ref());
        let Some(plan) = plan.map(|plan| plan.id) else {
            return;
        };
        let form = CustomForm::new(index, plan, None, window, cx);
        form.reveal.set(true);
        form.subject.update(cx, |area, cx| area.focus(window, cx));
        self.custom_form = Some(form);
        cx.notify();
    }

    /// Does something free to a custom scene and shows what went wrong.
    pub(super) fn custom_action<T>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&Bardo, VideoProjectId) -> Result<T, CustomSceneError>,
    ) -> bool {
        let Some(id) = self.project else {
            return false;
        };
        self.stay_on_custom();
        let result = action(self.bardo.read(cx), id);
        self.scenes_error = result.as_ref().err().map(CustomSceneError::message);
        self.load(window, cx);
        cx.notify();
        result.is_ok()
    }

    /// What was asked of the custom scene on screen may leave nothing of it
    /// to do: it stays on screen all the same, and another one that waits
    /// does not take its place.
    pub(super) fn stay_on_custom(&mut self) {
        if let Some(form) = &self.custom_form {
            self.selected_scene = Some(form.index);
        }
    }

    /// Asks for a writing: the change's words are the ones in the form.
    pub(super) fn start_custom(
        &self,
        id: VideoProjectId,
        index: usize,
        change: Option<ChangeOf>,
        consent: BudgetConsent,
        cx: &App,
    ) -> Result<JobId, CustomSceneError> {
        let order = match change {
            None => CustomOrder::Write,
            Some(of) => {
                let form = self.custom_form.as_ref().filter(|form| form.index == index);
                let note = form
                    .and_then(|form| form.change.as_ref())
                    .filter(|(asked, _)| *asked == of)
                    .map(|(_, note)| note.read(cx).value().to_string())
                    .ok_or(CustomSceneError::Nothing)?;
                CustomOrder::Change { of, note }
            }
        };
        (self.bardo.read(cx)).write_custom_scene(id, index, order, consent)
    }

    /// A writing the user asked for began: what it was asked with closes.
    pub(super) fn custom_started(&mut self) {
        if let Some(form) = self.custom_form.as_mut() {
            form.rewriting = false;
            form.change = None;
            form.wrong = None;
        }
    }

    /// Keeps the subject typed, which makes the scene custom, and with
    /// `write` writes it.
    fn keep_subject(&mut self, write: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.custom_form.as_mut() else {
            return;
        };
        let index = form.index;
        let typed = form.subject.read(cx).value().to_string();
        form.wrong = SceneSubject::new(&typed).err().map(|error| match error {
            SubjectError::Empty => Text::CustomSubjectEmpty,
            SubjectError::TooLong(_) => Text::CustomTooLong,
        });
        if form.wrong.is_some() {
            cx.notify();
            return;
        }
        let kept = self.custom_action(window, cx, |bardo, id| {
            bardo.set_scene_custom(id, index, &typed)
        });
        if let Some(form) = self.custom_form.as_mut().filter(|_| kept) {
            // Nothing typed is left to cancel.
            form.kept = Some(typed.trim().to_owned());
        }
        if kept && write {
            self.run_scene(
                SceneAction::CustomWrite(index),
                BudgetConsent::Ask,
                window,
                cx,
            );
        }
    }

    fn send_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.custom_form.as_mut() else {
            return;
        };
        let Some((of, note)) = &form.change else {
            return;
        };
        let (index, of) = (form.index, *of);
        form.wrong = SceneSubject::new(&note.read(cx).value())
            .err()
            .map(|error| match error {
                SubjectError::Empty => Text::CustomChangeEmpty,
                SubjectError::TooLong(_) => Text::CustomTooLong,
            });
        if form.wrong.is_some() {
            cx.notify();
            return;
        }
        let action = SceneAction::CustomChange(index, of);
        self.run_scene(action, BudgetConsent::Ask, window, cx);
    }

    /// Opens the change of `of`, with its field in view and ready to type.
    fn ask_change(&mut self, of: ChangeOf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.custom_form.as_ref() else {
            return;
        };
        // The texts of a version in another language are what it is asked
        // for, most of the time.
        let language = (of == ChangeOf::InUse).then_some(()).and_then(|()| {
            let view = self.scenes.as_ref()?;
            view.custom
                .scene(form.index)?
                .other_language
                .then_some(())?;
            let bardo = self.bardo.read(cx);
            let language = bardo.video_graphics_view(view.project.id).ok()?.language;
            let language = bardo.text(Text::ContentLanguageName(language));
            Some(bardo.text_with(Text::CustomChangeLanguage, &[("language", &language)]))
        });
        let note = area(language.unwrap_or_default(), window, cx);
        note.update(cx, |area, cx| area.focus(window, cx));
        self.edit_custom_form(cx, |form| {
            form.change = Some((of, note));
            form.rewriting = false;
            form.wrong = None;
            form.reveal.set(true);
        });
    }

    fn rewrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.custom_form.as_ref() else {
            return;
        };
        form.subject
            .clone()
            .update(cx, |area, cx| area.focus(window, cx));
        self.edit_custom_form(cx, |form| {
            form.rewriting = true;
            form.change = None;
            form.wrong = None;
            form.reveal.set(true);
        });
    }

    /// *Cancel*, of the field open.
    fn cancel_custom_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.custom_form.take() {
            Some(form) if !form.is_new() => {
                self.custom_form = Some(CustomForm::new(
                    form.index, form.plan, form.kept, window, cx,
                ));
            }
            _ => {}
        }
        cx.notify();
    }

    fn edit_custom_form(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut CustomForm)) {
        if let Some(form) = self.custom_form.as_mut() {
            edit(form);
        }
        cx.notify();
    }

    /// The usual and the most a writing costs, and who checks it.
    fn writing_cost(&self, estimate: Option<&WritingEstimate>, cx: &App) -> Option<AnyElement> {
        let checker = self.scenes.as_ref()?.custom.checker.as_ref();
        let estimate = estimate?;
        written_and_checked_note(
            self.bardo.read(cx),
            &estimate.most,
            Some(estimate.usual.total()),
            Text::EstimateCost,
            checker.map(|checker| model_name(checker.model()).to_owned()),
            cx,
        )
    }

    /// The Scenes stage of the inspector for a custom scene, or one *Custom*
    /// was just picked for: what leads (its clip and what waits for the
    /// user) and what follows the narration.
    pub(super) fn custom_sections(
        &self,
        index: usize,
        scene: &Scene,
        shows: Option<AnyElement>,
        busy: bool,
        cx: &Context<Self>,
    ) -> (Vec<InspectorSection>, Vec<InspectorSection>) {
        let Some(view) = self.scenes.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let bardo = self.bardo.read(cx);
        let shows = shows.map(|shows| InspectorSection::of([shows]).ruled());
        let custom = scene.custom_scene().filter(|_| scene.is_custom_scene());
        let mut rest: Vec<InspectorSection> = shows.into_iter().collect();
        let Some(custom) = custom else {
            let mut lead = Vec::new();
            if scene.is_custom_scene() {
                // A newer Bardo's: its clip plays, and that is all.
                lead.push(self.custom_media(index, scene, None, busy, cx));
                let note = match scene.custom() {
                    Some(StoredCustomScene::Readable(_)) | None => Text::CustomNoClip,
                    Some(_) => Text::CustomNewer,
                };
                lead.push(InspectorSection::of([kit::notice(
                    Tone::Info,
                    tr(bardo, note),
                    cx,
                )
                .text_caption()
                .into_any_element()]));
            } else {
                rest.extend(self.subject_section(index, None, busy, cx));
            }
            return (lead, rest);
        };
        let state = view.custom.scene(index);
        // With a version to review, the two stand side by side in its place.
        let writing = state.is_some_and(|state| state.being_written);
        let compares = custom.waiting().is_some() && !writing;
        // Stopped with no page yet, the stop says all there is.
        let bare = custom.in_use().is_none() && custom.writing().is_some() && !writing;
        let mut lead: Vec<InspectorSection> = (!compares && !bare)
            .then(|| self.custom_media(index, scene, state, busy, cx))
            .into_iter()
            .collect();
        lead.extend(self.custom_decisions(index, scene, custom, state, busy, cx));
        if let (Some(used), Some(state)) = (custom.in_use(), state) {
            rest.extend(self.custom_notes(index, used, state, cx));
            rest.extend(self.numbers_section(used, state, cx));
        }
        let subject = self.subject_section(index, Some(custom), busy, cx);
        if state.is_some_and(|state| state.state == CustomState::ToWrite) && !writing {
            // What there is to do on it: before the narration, not under it.
            lead.extend(subject.map(|section| InspectorSection {
                ruled: false,
                ..section
            }));
        } else {
            rest.extend(subject);
        }
        if let Some(used) = custom.in_use() {
            rest.push(self.page_section(index, used, cx));
        }
        (lead, rest)
    }

    /// What a change of a custom page left on a scene that shows another
    /// kind now: it still waits for the user there.
    pub(super) fn custom_aside_sections(
        &self,
        index: usize,
        scene: &Scene,
        busy: bool,
        cx: &Context<Self>,
    ) -> Vec<InspectorSection> {
        let Some(custom) = scene.custom_scene().filter(|_| !scene.is_custom_scene()) else {
            return Vec::new();
        };
        let state = self
            .scenes
            .as_ref()
            .and_then(|view| view.custom.scene(index));
        self.custom_decisions(index, scene, custom, state, busy, cx)
    }

    /// The clip in use by one of its frames, where the scene stands, who
    /// made it, and what can be done with it.
    fn custom_media(
        &self,
        index: usize,
        scene: &Scene,
        state: Option<&CustomSceneView>,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let frame = self.frame(false, cx);
        let mut media = InspectorSection::new(tr(bardo, Text::CustomTitle));
        // Before its first page there is no clip to leave room for.
        let made = scene
            .custom_scene()
            .is_none_or(|custom| custom.in_use().is_some());
        if made {
            media = media.body(clip_frame(
                bardo,
                self.custom_picture(scene, ChangeOf::InUse, cx),
                frame,
                cx,
            ));
        }
        let writing = state.is_some_and(|state| state.being_written);
        if writing {
            media = media.body(self.writing_step(index, scene, cx));
        } else if let Some(said) = self.custom_state_said(index, cx) {
            media = media.beside(kit::state(&said, cx));
        }
        let used = scene.custom_scene().and_then(CustomScene::in_use);
        if let Some(used) = used {
            media = media.body(kit::field_note(made_by(bardo, used), cx));
        }
        // Three of them are wider than a section's title line.
        let play = self.play(index, scene, ChangeOf::InUse, Text::ComposedPlay, cx);
        let has_play = play.is_some();
        let mut buttons = kit::buttons().children(play.map(kit::line_start));
        if used.is_some() && !writing {
            buttons = buttons
                .child(kit::line_start_if(
                    !has_play,
                    self.change_button(index, ChangeOf::InUse, busy, cx),
                ))
                .child(
                    kit::button(
                        ("custom-rewrite", index),
                        tr(bardo, Text::CustomFromScratch),
                        kit::Rank::Quiet,
                    )
                    .disabled(busy)
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.rewrite(window, cx)),
                    ),
                );
        }
        if has_play || (used.is_some() && !writing) {
            media = media.body(buttons);
        }
        media.anchor(TourAnchor::Control(Control::SceneCustomClip))
    }

    fn play(
        &self,
        index: usize,
        scene: &Scene,
        of: ChangeOf,
        label: Text,
        cx: &App,
    ) -> Option<Button> {
        let bardo = self.bardo.read(cx);
        let path = bardo.custom_clip_path(self.project?, scene, of)?;
        Some(
            kit::button(
                ("custom-play", index * 10 + of as usize),
                tr(bardo, label),
                kit::Rank::Quiet,
            )
            .on_click(move |_, _, cx| cx.open_with_system(&path)),
        )
    }

    fn change_button(&self, index: usize, of: ChangeOf, busy: bool, cx: &Context<Self>) -> Button {
        kit::button(
            ("custom-ask-change", index * 10 + of as usize),
            tr(self.bardo.read(cx), Text::CustomAskChange),
            kit::Rank::Quiet,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.ask_change(of, window, cx);
        }))
    }

    /// What the job at work does to scene `index` now.
    fn writing_step(&self, index: usize, scene: &Scene, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let custom = self.scenes.as_ref().map(|view| &view.custom);
        // The scenes of a job are written in the plan's order.
        let first = custom.and_then(|custom| {
            (custom.scenes.iter()).position(|scene| scene.as_ref().is_some_and(|s| s.being_written))
        });
        let running = custom
            .and_then(|custom| custom.writing.as_ref())
            .is_some_and(|job| job.state() == JobState::Running);
        let said = if first == Some(index) && running {
            step_said(bardo, scene.custom_scene())
        } else {
            tr(bardo, Text::CustomStepWaiting)
        };
        h_flex()
            .gap_2()
            .items_center()
            .child(Spinner::new().small())
            .child(div().min_w_0().text_body().child(said))
            .into_any_element()
    }

    /// Everything that waits for the user on a custom scene, and the change
    /// being asked for.
    fn custom_decisions(
        &self,
        index: usize,
        scene: &Scene,
        custom: &CustomScene,
        state: Option<&CustomSceneView>,
        busy: bool,
        cx: &Context<Self>,
    ) -> Vec<InspectorSection> {
        let aside = !scene.is_custom_scene();
        let being_written = state.is_some_and(|state| state.being_written);
        let mut sections = Vec::new();
        if being_written {
            if aside {
                let bardo = self.bardo.read(cx);
                sections.push(
                    InspectorSection::new(tr(bardo, Text::CustomAside))
                        .body(self.writing_step(index, scene, cx)),
                );
            }
            return sections;
        }
        if custom.waiting().is_some() {
            sections.push(self.review_section(index, scene, custom, busy, cx));
        }
        if let (Some(stop), Some(state)) = (custom.writing().map(|w| w.stop()), state) {
            sections.push(self.stopped_section(index, custom, &stop, state, busy, cx));
        }
        if custom.attempt().is_some() {
            sections.push(self.attempt_section(index, scene, custom, busy, cx));
        }
        if !aside && let Some(state) = state {
            sections.extend(match (state.state, state.hold) {
                (CustomState::WordsChanged, _) => Some(self.words_section(index, busy, cx)),
                (_, Some(CustomHold::ToFilm | CustomHold::NotFilmed)) => {
                    Some(self.film_section(index, custom, state, busy, cx))
                }
                _ => None,
            });
        }
        if aside {
            // On a scene of another kind, what each is of has to be said.
            let bardo = self.bardo.read(cx);
            for section in &mut sections {
                let what = section.label.replace(tr(bardo, Text::CustomAside));
                section.value = what;
                section.ruled = true;
            }
        }
        sections.extend(self.change_section(index, busy, cx));
        sections
    }

    fn stopped_section(
        &self,
        index: usize,
        custom: &CustomScene,
        stop: &WritingStop,
        state: &CustomSceneView,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let writing = custom.writing();
        let (why, detail) = match stop {
            WritingStop::Interrupted => (Text::CustomStoppedInterrupted, None),
            WritingStop::AnswerLost => (Text::CustomStoppedLost, None),
            WritingStop::NotAnswered(detail) => (Text::CustomStoppedNoAnswer, Some(detail)),
            WritingStop::MakerCannotRun(detail) => (Text::CustomStoppedBrowser, Some(detail)),
        };
        let why = kit::notice(Tone::Warning, tr(bardo, why), cx).text_caption();
        let mut section = InspectorSection::new(tr(bardo, Text::CustomStateStopped)).body(why);
        if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
            section = section.body(h_flex().child(kit::details(
                ("custom-stopped-details", index),
                tr(bardo, Text::Details),
                vec![SharedString::from(detail.clone())],
            )));
        }
        let change = writing.and_then(|writing| writing.change());
        if let Some(change) = change {
            let asked = bardo.text_with(Text::CustomChangeAsked, &[("note", &change.note)]);
            section = section.body(kit::field_note(asked, cx));
        }
        // With every answer in, what is left is free.
        let paid = state
            .estimate
            .as_ref()
            .filter(|estimate| !estimate.most.providers.is_empty());
        let left = match paid {
            Some(estimate) => estimate
                .most
                .ceiling_line(Text::CustomLeft, Some(estimate.usual.total()))
                .map(|line| crate::spend::cost_note(bardo, &line, cx)),
            None => {
                Some(kit::field_note(tr(bardo, Text::CustomLeftNothing), cx).into_any_element())
            }
        };
        let go_on = Action::on(
            ("custom-go-on", index),
            tr(bardo, Text::CustomGoOn),
            kit::Lead::Decision,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.run_scene(
                    SceneAction::CustomGoOn(index),
                    BudgetConsent::Ask,
                    window,
                    cx,
                );
            }),
        )
        .disabled(self.writing_held(cx))
        .held(busy);
        let discard = match custom.has_page() {
            true => Text::CustomDiscardChange,
            false => Text::CustomDiscardWriting,
        };
        let discard = kit::button(
            ("custom-discard-writing", index),
            tr(bardo, discard),
            kit::Rank::Quiet,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.custom_action(window, cx, |bardo, id| bardo.discard_writing(id, index));
        }));
        section
            .children_body(left)
            .body(kit::buttons().child(kit::action(&go_on, cx)).child(discard))
            .children_body(
                self.no_browser(cx)
                    .map(|why| self.browser_note(index, why, cx)),
            )
    }

    /// Two versions side by side, with the decision between them.
    fn review_section(
        &self,
        index: usize,
        scene: &Scene,
        custom: &CustomScene,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let aside = !scene.is_custom_scene();
        let shown = |of: ChangeOf, label: Text, play: Text| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .items_start()
                .child(super::scenes::field_label(tr(bardo, label)))
                .child(div().w_full().child(clip_frame(
                    bardo,
                    self.custom_picture(scene, of, cx),
                    self.frame(true, cx),
                    cx,
                )))
                .children(self.play(index, scene, of, play, cx))
        };
        let versions = h_flex()
            .gap_2()
            .items_start()
            .when(custom.in_use().is_some(), |row| {
                row.child(shown(
                    ChangeOf::InUse,
                    Text::SceneCurrentImage,
                    Text::CustomPlayCurrent,
                ))
            })
            .child(shown(
                ChangeOf::Waiting,
                Text::SceneNewImage,
                Text::CustomPlayNew,
            ))
            // Alone it keeps the size it has beside another, so that the
            // decision stays in view.
            .when(custom.in_use().is_none(), |row| {
                row.child(div().flex_1().min_w_0())
            });
        let mut section = InspectorSection::new(tr(bardo, Text::CustomReviewTitle)).body(versions);
        if let Some(new) = custom.waiting() {
            if let Some(note) = &new.note {
                let asked = bardo.text_with(Text::CustomChangeAsked, &[("note", note)]);
                section = section.body(kit::field_note(asked, cx));
            }
            section = section.body(kit::field_note(made_by(bardo, new), cx));
            section = section.children_body(findings_list(bardo, &new.findings, cx));
        }
        if aside {
            section = section.body(kit::field_note(tr(bardo, Text::CustomReviewAsideHint), cx));
        }
        let use_new = kit::button(
            ("custom-use-new", index),
            tr(bardo, Text::CustomUseNew),
            kit::Lead::Decision,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.custom_action(window, cx, |bardo, id| bardo.use_new_page(id, index));
        }));
        let keep = kit::button(
            ("custom-keep-current", index),
            tr(bardo, Text::CustomKeepCurrent),
            kit::Rank::Secondary,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.custom_action(window, cx, |bardo, id| bardo.keep_current_page(id, index));
        }));
        section
            .body(
                kit::buttons()
                    .child(use_new)
                    .child(keep)
                    .child(self.change_button(index, ChangeOf::Waiting, busy, cx)),
            )
            .anchor(TourAnchor::Control(Control::SceneCustomClip))
    }

    /// What did not come out right: its frames, what was wrong, and using
    /// it anyway.
    fn attempt_section(
        &self,
        index: usize,
        scene: &Scene,
        custom: &CustomScene,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let mut section = InspectorSection::new(tr(bardo, Text::CustomAttemptTitle));
        let (Some(attempt), Some(project)) = (custom.attempt(), self.project) else {
            return section;
        };
        section = section.body(match &attempt.cannot {
            Some(reason) => v_flex()
                .gap_1()
                .child(kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::CustomAttemptCannot),
                    cx,
                ))
                .child(kit::well(cx).text_caption().child(said(reason)))
                .into_any_element(),
            None => kit::notice(Tone::Warning, tr(bardo, Text::CustomAttemptHint), cx)
                .text_caption()
                .into_any_element(),
        });
        let upright = self.frame(false, cx).is_upright();
        let frames = bardo.attempt_frames(project, scene);
        if !frames.is_empty() {
            let columns = if upright { 3 } else { 2 };
            section = section.body(
                div().grid().grid_cols(columns).gap_2().children(
                    frames
                        .into_iter()
                        .zip(&attempt.frames)
                        .map(|(path, frame)| {
                            let at = bardo.seconds(Duration::from_millis(frame.at_ms));
                            v_flex()
                                .min_w_0()
                                .gap_1()
                                .child(framed_picture(
                                    Some(
                                        framed(path, ObjectFit::Contain, upright)
                                            .into_any_element(),
                                    ),
                                    SharedString::default(),
                                    self.frame(true, cx),
                                    cx,
                                ))
                                .child(kit::field_note(
                                    bardo.text_with(Text::CustomFrameAt, &[("seconds", &at)]),
                                    cx,
                                ))
                        }),
                ),
            );
        }
        if !attempt.faults.is_empty() {
            section = section.body(
                v_flex()
                    .gap_1()
                    .child(super::scenes::field_label(tr(
                        bardo,
                        Text::CustomAttemptWhy,
                    )))
                    .children(
                        (attempt.faults.iter())
                            .map(|fault| div().text_caption().child(said(&fault.text))),
                    ),
            );
        }
        let mut buttons = kit::buttons();
        if attempt.page.is_some() {
            buttons = buttons
                .child(
                    kit::button(
                        ("custom-use-attempt", index),
                        tr(bardo, Text::CustomUseAnyway),
                        kit::Rank::Secondary,
                    )
                    .disabled(busy)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.custom_action(window, cx, |bardo, id| {
                                bardo.use_attempt(id, index)
                            });
                        },
                    )),
                )
                .child(self.change_button(index, ChangeOf::Attempt, busy, cx));
        } else if attempt.cannot.is_none() {
            section = section.body(kit::field_note(tr(bardo, Text::CustomAttemptNoPage), cx));
        }
        section.body(
            buttons.child(
                kit::button(
                    ("custom-discard-attempt", index),
                    tr(bardo, Text::CustomDiscardAttempt),
                    kit::Rank::Quiet,
                )
                .disabled(busy)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.custom_action(window, cx, |bardo, id| bardo.discard_attempt(id, index));
                })),
            ),
        )
    }

    fn words_section(&self, index: usize, busy: bool, cx: &Context<Self>) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let film = kit::button(
            ("custom-film-words", index),
            tr(bardo, Text::CustomFilmNewWords),
            kit::Lead::Decision,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.custom_action(window, cx, |bardo, id| bardo.film_with_new_words(id, index));
        }));
        InspectorSection::new(tr(bardo, Text::CustomWordsTitle))
            .body(kit::notice(Tone::Warning, tr(bardo, Text::CustomWordsHint), cx).text_caption())
            .body(kit::buttons().child(film))
    }

    /// What holds the clip back, and the free ways out of it.
    fn film_section(
        &self,
        index: usize,
        custom: &CustomScene,
        state: &CustomSceneView,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let failed = (state.hold == Some(CustomHold::NotFilmed))
            .then(|| custom.in_use()?.not_filmed.as_ref())
            .flatten();
        let mut section = InspectorSection::new(tr(
            bardo,
            match state.hold {
                Some(CustomHold::NotFilmed) => Text::CustomStateNotFilmed,
                _ => Text::CustomStateToFilm,
            },
        ));
        match failed {
            None => {
                // It films by itself only with a browser that passes, and
                // one being filmed waits for nothing.
                let filming = self.scenes.as_ref().is_some_and(|view| {
                    (view.custom.filming.as_ref()).is_some_and(|job| job.state().is_active())
                });
                section = match self.no_browser(cx) {
                    _ if filming => {
                        section.body(kit::field_note(tr(bardo, Text::CustomFilmingRuns), cx))
                    }
                    Some(why) => section.body(self.browser_note(index, why, cx)),
                    None => section.body(kit::field_note(tr(bardo, Text::CustomToFilmHint), cx)),
                };
            }
            Some(failed) => {
                let why = match failed.why {
                    NotFilmedWhy::NoBrowser => Text::CustomNotFilmedBrowser,
                    NotFilmedWhy::Page => Text::CustomNotFilmedPage,
                    NotFilmedWhy::Files => Text::CustomNotFilmedFiles,
                };
                section = section
                    .body(kit::notice(Tone::Danger, tr(bardo, why), cx).text_caption())
                    .body(h_flex().child(kit::details(
                        ("custom-not-filmed-details", index),
                        tr(bardo, Text::Details),
                        vec![SharedString::from(failed.detail.clone())],
                    )));
            }
        }
        let film = kit::button(
            ("custom-film-now", index),
            tr(bardo, Text::CustomFilmNow),
            kit::Lead::Decision,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.custom_action(window, cx, |bardo, id| bardo.film_now(id, index));
        }));
        let mut buttons = kit::buttons().child(film);
        if custom.clip().is_some() {
            buttons = buttons.child(
                kit::button(
                    ("custom-keep-clip", index),
                    tr(bardo, Text::CustomKeepClip),
                    kit::Rank::Secondary,
                )
                .disabled(busy)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.custom_action(window, cx, |bardo, id| bardo.keep_custom_clip(id, index));
                })),
            );
        }
        if failed.is_some_and(|failed| failed.why == NotFilmedWhy::NoBrowser) {
            buttons = buttons.child(
                kit::button(
                    ("custom-film-browsers", index),
                    tr(bardo, Text::CustomBrowserOpen),
                    kit::Rank::Quiet,
                )
                .on_click(|_, window, cx| {
                    guide::go(GuidePlace::Settings(SettingsTab::CustomScenes), window, cx)
                }),
            );
        }
        let mut section = section.body(buttons);
        if custom.clip().is_some() {
            section = section.body(kit::field_note(tr(bardo, Text::CustomKeepClipHint), cx));
        }
        section
    }

    /// The change being asked for: its words, what it costs, and sending it.
    fn change_section(
        &self,
        index: usize,
        busy: bool,
        cx: &Context<Self>,
    ) -> Option<InspectorSection> {
        let form = self
            .custom_form
            .as_ref()
            .filter(|form| form.index == index)?;
        let (_, note) = form.change.as_ref()?;
        let bardo = self.bardo.read(cx);
        let estimate = self.scenes.as_ref()?.custom.change.as_ref();
        let send = Action::on(
            ("custom-send-change", index),
            tr(bardo, Text::CustomChangeSend),
            kit::Lead::Decision,
            cx.listener(|this, _: &ClickEvent, window, cx| this.send_change(window, cx)),
        )
        .disabled(self.writing_held(cx))
        .held(busy);
        let body = v_flex()
            .relative()
            .gap_2()
            .child(kit::text_area(note))
            .children((form.wrong).map(|wrong| kit::field_error(tr(bardo, wrong), cx)))
            .child(kit::field_note(tr(bardo, Text::CustomChangeHint), cx))
            .children(self.writing_cost(estimate, cx))
            .child(
                kit::buttons()
                    .child(kit::action(&send, cx))
                    .child(self.cancel_button(index, cx)),
            )
            .children(
                self.no_browser(cx)
                    .map(|why| self.browser_note(index, why, cx)),
            )
            .child(kit::reveal_once(
                Rc::clone(&form.reveal),
                Some(&self.inspector_scroll),
            ));
        Some(InspectorSection::new(tr(bardo, Text::CustomChangeLabel)).body(body))
    }

    fn cancel_button(&self, index: usize, cx: &Context<Self>) -> Button {
        kit::button(
            ("custom-cancel", index),
            tr(self.bardo.read(cx), Text::CustomCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.cancel_custom_form(window, cx);
        }))
    }

    /// What the scene must show: a field while nothing is written of it, or
    /// it is written from scratch, with what writing costs; else its words.
    fn subject_section(
        &self,
        index: usize,
        custom: Option<&CustomScene>,
        busy: bool,
        cx: &Context<Self>,
    ) -> Option<InspectorSection> {
        let form = self
            .custom_form
            .as_ref()
            .filter(|form| form.index == index)?;
        let view = self.scenes.as_ref()?;
        let bardo = self.bardo.read(cx);
        let started = custom.is_some_and(|custom| custom.has_page() || custom.writing().is_some());
        let title = InspectorSection::new(tr(bardo, Text::CustomSubject)).beside(guide::info(
            bardo,
            ("custom-info", index),
            tr(bardo, Text::CustomSceneHint),
            guide::refs::SCENES_CUSTOM,
        ));
        let being_written = (view.custom.scene(index)).is_some_and(|scene| scene.being_written);
        if being_written || (started && !form.rewriting) {
            let subject = custom.map(|custom| custom.subject().to_owned());
            let mut section = title.body(
                kit::well(cx)
                    .text_body()
                    .child(SharedString::from(subject.unwrap_or_default())),
            );
            // With no page the media section has no such button.
            if !being_written && custom.is_some_and(|custom| custom.in_use().is_none()) {
                section = section.action(
                    kit::button(
                        ("custom-rewrite-subject", index),
                        tr(bardo, Text::CustomFromScratch),
                        kit::Rank::Quiet,
                    )
                    .disabled(busy)
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.rewrite(window, cx)),
                    ),
                );
            }
            return Some(
                section
                    .ruled()
                    .anchor(TourAnchor::Control(Control::SceneCustomWrite)),
            );
        }
        let write = match started {
            true => Text::CustomFromScratch,
            false => Text::CustomWrite,
        };
        let write = Action::on(
            ("custom-write", index),
            tr(bardo, write),
            kit::Lead::Decision,
            cx.listener(|this, _: &ClickEvent, window, cx| this.keep_subject(true, window, cx)),
        )
        .disabled(self.writing_held(cx))
        .held(busy);
        let mut buttons = kit::buttons().child(kit::action(&write, cx));
        // One saved as it reads has nothing left to save.
        let saves = !started && (form.is_new() || form.touched(cx));
        if saves {
            buttons = buttons.child(
                kit::button(
                    ("custom-later", index),
                    tr(bardo, Text::CustomWriteLater),
                    kit::Rank::Secondary,
                )
                .disabled(busy)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.keep_subject(false, window, cx);
                })),
            );
        }
        if form.is_new() || form.rewriting || form.touched(cx) {
            buttons = buttons.child(self.cancel_button(index, cx));
        }
        let wrong = form.wrong.filter(|_| form.change.is_none());
        let after = match started {
            true => Some(Text::CustomFromScratchHint),
            false => saves.then_some(Text::CustomWriteLaterHint),
        };
        let body = v_flex()
            .relative()
            .gap_2()
            .child(kit::text_area(&form.subject))
            .children(wrong.map(|wrong| kit::field_error(tr(bardo, wrong), cx)))
            .child(kit::field_note(tr(bardo, Text::CustomSubjectHint), cx))
            .children(self.writing_cost(view.custom.whole.as_ref(), cx))
            .child(buttons)
            .children(after.map(|after| kit::field_note(tr(bardo, after), cx)))
            .children(
                self.no_browser(cx)
                    .map(|why| self.browser_note(index, why, cx)),
            )
            .child(kit::reveal_once(
                Rc::clone(&form.reveal),
                Some(&self.inspector_scroll),
            ));
        Some(
            title
                .body(body)
                .ruled()
                .anchor(TourAnchor::Control(Control::SceneCustomWrite)),
        )
    }

    /// What there is to look at in the version in use: what the free checks
    /// found, and where it no longer matches the video.
    fn custom_notes(
        &self,
        index: usize,
        used: &PageVersion,
        state: &CustomSceneView,
        cx: &App,
    ) -> Option<InspectorSection> {
        let bardo = self.bardo.read(cx);
        let mut notes: Vec<AnyElement> = Vec::new();
        if let Some(found) = findings_list(bardo, &used.findings, cx) {
            notes.push(found);
        }
        for (shown, text) in [
            (state.other_frame, Text::CustomOtherFrame),
            (state.other_faces, Text::CustomOtherFaces),
        ] {
            if shown {
                notes.push(
                    kit::notice(Tone::Info, tr(bardo, text), cx)
                        .text_caption()
                        .into_any_element(),
                );
            }
        }
        if state.other_language {
            notes.push(
                v_flex()
                    .gap_1()
                    .items_start()
                    .child(kit::chip(
                        Tone::Warning,
                        tr(bardo, Text::CustomOtherLanguage),
                        cx,
                    ))
                    .child(kit::field_note(
                        tr(bardo, Text::CustomOtherLanguageHint),
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        if notes.is_empty() {
            return None;
        }
        let mut section = InspectorSection::new(tr(bardo, Text::CustomFindingsTitle));
        if !used.findings.is_empty() {
            section = section.beside(guide::info(
                bardo,
                ("custom-findings-info", index),
                tr(bardo, Text::CustomFindingsHint),
                guide::refs::SCENES_CUSTOM_CHECKS,
            ));
        }
        section.body = notes;
        Some(section.ruled())
    }

    /// Each number on screen, where it comes from, and what the value check
    /// says of it.
    fn numbers_section(
        &self,
        used: &PageVersion,
        state: &CustomSceneView,
        cx: &App,
    ) -> Option<InspectorSection> {
        if used.numbers.is_empty() {
            return None;
        }
        let composed = &self.scenes.as_ref()?.composed;
        let bardo = self.bardo.read(cx);
        let rows = used.numbers.iter().enumerate().map(|(at, number)| {
            let origin = match &number.origin {
                NumberOrigin::Narration => tr(bardo, Text::CustomNumberNarration),
                NumberOrigin::Scale => tr(bardo, Text::CustomNumberScale),
                NumberOrigin::Entry { .. } => {
                    match number.entry().and_then(|entry| composed.entry(entry)) {
                        Some(entry) => {
                            let entry = composed_scenes::entry_name(entry);
                            bardo
                                .text_with(Text::CustomNumberEntry, &[("entry", &entry)])
                                .into()
                        }
                        None => tr(bardo, Text::CustomNumberEntryOther),
                    }
                }
            };
            let flags = (state.flags.iter())
                .filter(|(flagged, _)| *flagged == at)
                .map(|(_, flag)| kit::field_error(tr(bardo, Text::ComposedFlagName(*flag)), cx));
            v_flex()
                .min_w_0()
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_2()
                        .items_baseline()
                        .child(
                            div()
                                .min_w_0()
                                .text_body()
                                .child(SharedString::from(number.number.clone())),
                        )
                        .child(kit::field_note(origin, cx).min_w_0()),
                )
                .children(flags)
        });
        Some(
            InspectorSection::new(tr(bardo, Text::CustomNumbersTitle))
                .body(kit::field_note(tr(bardo, Text::CustomNumbersHint), cx))
                .body(v_flex().gap_2().children(rows))
                .ruled(),
        )
    }

    /// The page's own text, folded: to read and copy, never to edit.
    fn page_section(
        &self,
        index: usize,
        used: &PageVersion,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let form = self.custom_form.as_ref().filter(|form| form.index == index);
        let open = form.is_some_and(|form| form.page_open);
        let copied = form.is_some_and(|form| form.copied);
        let page = SharedString::from(used.page.clone());
        let text = page.to_string();
        let mut section = InspectorSection::new(tr(bardo, Text::CustomPageText))
            .action(
                kit::button(
                    ("custom-page-show", index),
                    tr(
                        bardo,
                        match open {
                            true => Text::CustomPageHide,
                            false => Text::CustomPageShow,
                        },
                    ),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit_custom_form(cx, |form| form.page_open = !open);
                })),
            )
            .action(
                kit::button(
                    ("custom-page-copy", index),
                    tr(
                        bardo,
                        match copied {
                            true => Text::CustomPageCopied,
                            false => Text::CustomPageCopy,
                        },
                    ),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    this.edit_custom_form(cx, |form| form.copied = true);
                })),
            )
            .body(kit::field_note(tr(bardo, Text::CustomPageTextHint), cx));
        if open {
            section = section.body(
                kit::well(cx)
                    .id(("custom-page-text", index))
                    .max_h(kit::fixed(PAGE_TEXT))
                    .overflow_y_scroll()
                    .text_caption()
                    .child(page),
            );
        }
        section.ruled()
    }

    /// Where scene `index` stands as a custom scene, in a word: what the
    /// grid, the table and the inspector say. `None` when nothing of it
    /// waits, or it is another kind with nothing left of one.
    pub(super) fn custom_state_said(&self, index: usize, cx: &App) -> Option<State> {
        let view = self.scenes.as_ref()?;
        let scene = view.plan.as_ref()?.scenes().get(index)?;
        let bardo = self.bardo.read(cx);
        let aside = !scene.is_custom_scene();
        let attempt = scene.custom_scene().is_some_and(|s| s.attempt().is_some());
        let state = view.custom.scene(index);
        let filming = (view.custom.filming.as_ref()).is_some_and(|job| job.state().is_active());
        let (tone, text) = match state {
            Some(state) if state.being_written => (Some(Tone::Info), Text::CustomStateWriting),
            Some(state) if aside => match state.state {
                CustomState::Stopped => (Some(Tone::Warning), Text::CustomAsideStopped),
                _ => (Some(Tone::Info), Text::CustomAsideReview),
            },
            Some(CustomSceneView {
                hold: Some(CustomHold::NotFilmed),
                ..
            }) => (Some(Tone::Danger), Text::CustomStateNotFilmed),
            Some(state) => match state.state {
                CustomState::ToWrite if attempt => (Some(Tone::Warning), Text::CustomAttemptTitle),
                CustomState::ToWrite => (None, Text::CustomStateToWrite),
                CustomState::Stopped => (Some(Tone::Warning), Text::CustomStateStopped),
                CustomState::ToFilm if filming => (Some(Tone::Info), Text::CustomStateFilming),
                CustomState::ToFilm => (None, Text::CustomStateToFilm),
                CustomState::WordsChanged => (Some(Tone::Warning), Text::CustomStateWords),
                CustomState::Review => (Some(Tone::Info), Text::SceneCardReview),
                CustomState::Ready | CustomState::Newer if attempt => {
                    (Some(Tone::Warning), Text::CustomAttemptTitle)
                }
                CustomState::Ready | CustomState::Newer => return None,
            },
            None if aside && attempt => (Some(Tone::Warning), Text::CustomAsideAttempt),
            None => return None,
        };
        let word = tr(bardo, text);
        Some(match tone {
            Some(tone) => State::toned(tone, word),
            None => State::to_do(word),
        })
    }

    /// *Write custom scenes (n)* and *Film now (n)*, for the stage's bar.
    /// The first leads where `leads`; what it costs stands in full right
    /// under the bar, which a narrow one would leave to a tooltip.
    pub(super) fn custom_tools(&self, leads: bool, cx: &Context<Self>) -> Vec<Action> {
        let Some(view) = self.scenes.as_ref().filter(|view| !view.is_busy()) else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        let film = view.custom.holds();
        let film = film.to_film + film.not_filmed;
        let write = view.custom.to_write.len();
        let film = (film > 0).then(|| {
            Action::on(
                "film-custom-scenes",
                bardo.text_with(Text::CustomFilmAll, &[("n", &film.to_string())]),
                kit::Rank::Secondary,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.custom_action(window, cx, |bardo, id| bardo.film_all_now(id));
                }),
            )
            .estimate(Some(tr(bardo, Text::CustomFilmFree)))
        });
        let write = (write > 0).then(|| {
            Action::on(
                "write-custom-scenes",
                bardo.text_with(Text::CustomWriteAll, &[("n", &write.to_string())]),
                kit::lead_if(leads, kit::Lead::NextStep),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.run_scene(SceneAction::WriteCustom, BudgetConsent::Ask, window, cx);
                }),
            )
            .anchor(TourAnchor::Control(Control::ScenesWriteCustom))
            .disabled(self.writing_held(cx))
        });
        film.into_iter().chain(write).collect()
    }

    /// The jobs that write and film custom scenes, with *Stop* while one is
    /// at work, and why one stopped while scenes still wait for it.
    pub(super) fn custom_jobs(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.scenes.as_ref() else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        let custom = &view.custom;
        let holds = custom.holds();
        let stopped = (custom.scenes.iter().flatten())
            .any(|scene| matches!(scene.state, CustomState::ToWrite | CustomState::Stopped));
        let jobs = [
            (
                "custom-writing",
                custom.writing.as_ref(),
                Text::CustomWritingRuns,
                Text::CustomWritingStopped,
                stopped,
            ),
            (
                "custom-filming",
                custom.filming.as_ref(),
                Text::CustomFilmingRuns,
                Text::CustomFilmingStopped,
                holds.to_film + holds.not_filmed > 0,
            ),
        ];
        let mut rows: Vec<AnyElement> = jobs
            .into_iter()
            .filter_map(|(id, job, runs, over, waits)| {
                self.custom_job(id, job?, (runs, over), waits, cx)
            })
            .collect();
        if !custom.to_write.is_empty() && !view.is_busy() {
            let what = bardo.text_with(
                Text::CustomWriteAll,
                &[("n", &custom.to_write.len().to_string())],
            );
            let cost = self.writing_cost(custom.estimate.as_ref(), cx);
            rows.extend(cost.map(|cost| {
                h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .items_baseline()
                    .child(super::scenes::field_label(what.into()))
                    .child(cost)
                    .into_any_element()
            }));
        }
        let lost = custom.estimate.as_ref().map_or(0, |estimate| estimate.lost);
        if lost > 0 && !view.is_busy() {
            let said = match lost {
                1 => tr(bardo, Text::CustomLostOne),
                _ => bardo
                    .text_with(Text::CustomLostMany, &[("n", &lost.to_string())])
                    .into(),
            };
            rows.push(
                kit::notice(Tone::Warning, said, cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        rows
    }

    fn custom_job(
        &self,
        id: &'static str,
        job: &Job,
        (runs, over): (Text, Text),
        waits: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        if job.state().is_active() {
            let of = job.id();
            let done = format!("{}%", job.progress().permille() / 10);
            return Some(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().min_w_0().text_body().child(tr(bardo, runs)))
                    .child(kit::field_note(done, cx))
                    .child(
                        kit::button(id, tr(bardo, Text::CustomJobCancel), kit::Rank::Quiet)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                // One already over has nothing to stop.
                                let _ = this.bardo.read(cx).cancel_job(of);
                                this.load(window, cx);
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        let failure = job.failure().filter(|_| waits)?;
        if job.state() != JobState::Failed {
            return None;
        }
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(Tone::Danger, tr(bardo, over), cx))
                .child(kit::failure(
                    id,
                    tr(bardo, Text::JobFailureKindName(failure.kind)),
                    tr(bardo, Text::Details),
                    failure.detail.clone(),
                ))
                .into_any_element(),
        )
    }
}

/// The clip of a version of custom `scene`, and the moment of it that
/// stands for it.
fn custom_frame(
    bardo: &Bardo,
    project: VideoProjectId,
    scene: &Scene,
    of: ChangeOf,
) -> Option<(PathBuf, Duration)> {
    let path = bardo.custom_clip_path(project, scene, of)?;
    let stored = scene.custom()?;
    let clip = match stored.scene() {
        Some(scene) => scene.version(of)?.clip.as_ref()?,
        None => stored.clip()?,
    };
    Some((path, settled(clip.length())))
}

fn clip_frame(bardo: &Bardo, picture: Option<PathBuf>, frame: Frame, cx: &App) -> AnyElement {
    let picture =
        picture.map(|path| framed(path, ObjectFit::Contain, frame.is_upright()).into_any_element());
    framed_picture(picture, tr(bardo, Text::CustomNoClip), frame, cx)
}

/// What a writing does now, or did last.
fn step_said(bardo: &Bardo, custom: Option<&CustomScene>) -> SharedString {
    let writing = custom.and_then(CustomScene::writing);
    let step = writing.map_or(WritingStep::Write, |writing| writing.next());
    let done = writing.map_or(0, |writing| writing.corrections());
    let n = |text: Text, n: u8| bardo.text_with(text, &[("n", &n.to_string())]).into();
    match step {
        WritingStep::Write => tr(bardo, Text::CustomStepWrite),
        WritingStep::Check | WritingStep::Over if done == 0 => tr(bardo, Text::CustomStepCheck),
        WritingStep::Check | WritingStep::Over => n(Text::CustomStepCheckAgain, done),
        WritingStep::Correct => n(Text::CustomStepCorrect, done + 1),
        WritingStep::Clip => tr(bardo, Text::CustomStepClip),
    }
}

/// Who wrote a page, who checked it when that was another model, with how
/// many corrections, and what filmed it.
fn made_by(bardo: &Bardo, page: &PageVersion) -> SharedString {
    let mut parts: Vec<String> = Vec::new();
    if let Some(writer) = &page.writer {
        parts.push(bardo.text_with(Text::CustomWrittenBy, &[("model", &author(writer))]));
    }
    if let Some(checker) = page
        .checker
        .as_ref()
        .filter(|c| Some(*c) != page.writer.as_ref())
    {
        parts.push(bardo.text_with(Text::CustomCheckedBy, &[("model", &author(checker))]));
    }
    parts.push(match page.corrections {
        0 => bardo.text(Text::CustomCorrectionsNone).into_owned(),
        1 => bardo.text(Text::CustomCorrectionsOne).into_owned(),
        n => bardo.text_with(Text::CustomCorrectionsMany, &[("n", &n.to_string())]),
    });
    if let Some(clip) = &page.clip {
        let browser = crate::browsers::short_name(&clip.browser);
        parts.push(bardo.text_with(Text::CustomFilmedWith, &[("browser", &browser)]));
    }
    SharedString::from(parts.join(" · "))
}

/// What the free checks found, in the user's words.
fn findings_list(bardo: &Bardo, findings: &[CodeFinding], cx: &App) -> Option<AnyElement> {
    // Two motions that end together read the same: said once.
    let mut said: Vec<String> = Vec::new();
    for finding in findings {
        let line = finding_said(bardo, finding);
        if !said.contains(&line) {
            said.push(line);
        }
    }
    (!said.is_empty()).then(|| {
        v_flex()
            .gap_1()
            .children(
                said.into_iter()
                    .map(|line| kit::notice(Tone::Warning, line, cx).text_caption()),
            )
            .into_any_element()
    })
}

fn finding_said(bardo: &Bardo, finding: &CodeFinding) -> String {
    let short = |text: &str| said(text).to_string();
    match finding {
        CodeFinding::Outside { text } => {
            bardo.text_with(Text::CustomFindingOutside, &[("text", &short(text))])
        }
        CodeFinding::TextOverText { text, other } => bardo.text_with(
            Text::CustomFindingOver,
            &[("text", &short(text)), ("other", &short(other))],
        ),
        CodeFinding::Small { text, .. } => {
            bardo.text_with(Text::CustomFindingSmall, &[("text", &short(text))])
        }
        CodeFinding::Late { milliseconds, .. } => {
            let at = bardo.seconds(Duration::from_millis(*milliseconds));
            bardo.text_with(Text::CustomFindingLate, &[("seconds", &at)])
        }
        CodeFinding::Endless { text, .. } => {
            bardo.text_with(Text::CustomFindingEndless, &[("text", &short(text))])
        }
        CodeFinding::EmptyStart => bardo.text(Text::CustomFindingEmpty).into_owned(),
        CodeFinding::Typeface { .. } => bardo.text(Text::CustomFindingTypeface).into_owned(),
        CodeFinding::NoOrigin { number } => {
            bardo.text_with(Text::CustomFindingNoOrigin, &[("number", number)])
        }
    }
}

/// A text of the page's or the model's, on one paragraph and never longer
/// than reads at a glance.
fn said(text: &str) -> SharedString {
    const SHOWN: usize = 400;
    let mut words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = words.char_indices().nth(SHOWN) {
        words.truncate(end);
        words.push('…');
    }
    SharedString::from(words)
}
