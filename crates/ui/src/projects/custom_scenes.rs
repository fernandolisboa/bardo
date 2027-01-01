//! Custom scenes on the Scenes stage (#742, ADR-0066): what a scene must
//! show and what writing it costs, its clip with who wrote it, what the
//! free checks and the numbers say, a change asked for in the user's own
//! words, and every decision a writing leaves: going on, choosing between
//! two versions, using an attempt, filming with the new words. A written 3D
//! scene (#736) is written the same way: what is said and done for it alone
//! is told by its [`CodeKind`].

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crate::kit::Button;
use bardo_app::bardo_domain::{
    AttemptFrame, ChangeOf, CodeAuthor, CodeFinding, CustomScene, CustomState, Job, JobId,
    JobState, NotFilmedWhy, NumberOrigin, PageVersion, Said, Scene, SceneKind, ScenePlan,
    ScenePlanId, SceneSubject, StoredCustomScene, SubjectError, TextModelRef, TypedText,
    VideoProjectId, WritingStep, WritingStop,
};
use bardo_app::{
    Bardo, BudgetConsent, ChangeSent, CodeKind, Control, CustomHold, CustomOrder, CustomSceneError,
    CustomSceneView, GuidePlace, ScenesView, SettingsTab, Stage, Text, ThreeDSceneError,
    TourAnchor, WritingEstimate, model_name, scene_states,
};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Entity, ObjectFit, SharedString,
    Subscription, Window, div,
};

use super::scenes::{Frame, SceneAction, framed, framed_picture};
use super::{ProjectsScreen, composed_scenes};
use crate::guide;
use crate::kit::Scrolls as _;
use crate::kit::{self, TextRoles as _, Tone};
use crate::parts::{Action, InspectorSection, Notice, Price, State};
use crate::shell::tr;
use crate::spend::written_and_checked_price;

mod kept;

pub(super) use kept::is_started;

/// How high the page's text stands before it scrolls, in px at 100%.
const PAGE_TEXT: f32 = 320.;

/// What is said of a written scene of `kind`: of a custom scene's page, or
/// of a 3D scene's script.
fn words<T>(kind: CodeKind, page: T, script: T) -> T {
    match kind {
        CodeKind::Page => page,
        CodeKind::Script => script,
    }
}

/// What the stage knows of the writing of one kind of scene.
pub(super) struct Writings<'a> {
    whole: Option<&'a WritingEstimate>,
    change: Option<&'a WritingEstimate>,
    estimate: Option<&'a WritingEstimate>,
    checker: Option<&'a TextModelRef>,
    writing: Option<&'a Job>,
    change_sent: Option<&'a ChangeSent>,
    pub(super) to_write: &'a [usize],
}

impl<'a> Writings<'a> {
    pub(super) fn of(view: &'a ScenesView, kind: CodeKind) -> Self {
        match kind {
            CodeKind::Page => Self {
                whole: view.custom.whole.as_ref(),
                change: view.custom.change.as_ref(),
                estimate: view.custom.estimate.as_ref(),
                checker: view.custom.checker.as_ref(),
                writing: view.custom.writing.as_ref(),
                change_sent: view.custom.change_sent.as_ref(),
                to_write: &view.custom.to_write,
            },
            CodeKind::Script => {
                let written = &view.three_d.written;
                Self {
                    whole: written.whole.as_ref(),
                    change: written.change.as_ref(),
                    estimate: written.estimate.as_ref(),
                    checker: written.checker.as_ref(),
                    writing: written.writing.as_ref(),
                    change_sent: written.change_sent.as_ref(),
                    to_write: &written.to_write,
                }
            }
        }
    }
}

/// Whether the job at work writes scene `index`, or will.
fn being_written(view: &ScenesView, kind: CodeKind, index: usize) -> bool {
    match kind {
        CodeKind::Page => (view.custom.scene(index)).is_some_and(|scene| scene.being_written),
        CodeKind::Script => {
            (view.three_d.written.scene(index)).is_some_and(|scene| scene.being_written)
        }
    }
}

/// What the inspector holds open of the custom scene it shows, or of the
/// written 3D scene.
pub(super) struct CustomForm {
    kind: CodeKind,
    index: usize,
    plan: ScenePlanId,
    /// What the scene keeps as its subject; `None` for a scene that is not
    /// custom yet, which *Write it* and *Save for later* make so.
    kept: Option<String>,
    subject: Area,
    /// *Write from scratch* was pressed: the subject is a field again.
    rewriting: bool,
    change: Option<Change>,
    /// What is wrong with the field last sent.
    wrong: Option<(TypedText, Text)>,
    page_open: bool,
    copied: bool,
    /// The field just opened, still to be scrolled into view.
    reveal: Rc<Cell<bool>>,
}

/// The change being asked for.
struct Change {
    /// The version it is of, told by its page: a newer one that is used
    /// takes the place of another, and what was asked of it goes along.
    page: Said,
    /// Where that version is now.
    of: ChangeOf,
    /// What the field opened with, which is nothing the user typed.
    over: String,
    note: Area,
}

/// A field, whose typing is kept while it is not saved.
struct Area {
    text: Entity<TextareaState>,
    _typing: Subscription,
}

impl Area {
    fn new(text: String, window: &mut Window, cx: &mut Context<ProjectsScreen>) -> Self {
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 10)
                .default_value(text)
        });
        let typing = cx.subscribe(&text, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.unsaved.touched();
                cx.notify();
            }
        });
        Self {
            text,
            _typing: typing,
        }
    }

    fn typed(&self, cx: &App) -> String {
        self.text.read(cx).value().to_string()
    }

    fn focus(&self, window: &mut Window, cx: &mut Context<ProjectsScreen>) {
        self.text.update(cx, |area, cx| area.focus(window, cx));
    }
}

impl CustomForm {
    /// Whether its scene is not custom yet.
    fn is_new(&self) -> bool {
        self.kept.is_none()
    }

    /// Whether the subject typed is not the one the scene keeps.
    fn subject_edited(&self, cx: &App) -> bool {
        self.subject.typed(cx).trim() != self.kept.as_deref().unwrap_or_default().trim()
    }
}

/// The kind of code whose form the inspector holds for `scene`: of what it
/// shows, or of what it shows no more that still waits for the user.
/// `held` is the one held already.
fn form_kind(scene: &Scene, held: Option<CodeKind>) -> CodeKind {
    if let Some(shown) = CodeKind::of(scene) {
        return shown;
    }
    let waits = |kind: &CodeKind| {
        (kind.record(scene)).is_some_and(|code| {
            code.waiting().is_some() || code.writing().is_some() || code.attempt().is_some()
        })
    };
    (held.filter(|kind| kind.record(scene).is_some()))
        .or_else(|| CodeKind::ALL.into_iter().find(waits))
        .unwrap_or(CodeKind::Page)
}

/// The name of the model that wrote or checked a page.
fn author(author: &CodeAuthor) -> String {
    model_name(&author.model).to_owned()
}

impl ProjectsScreen {
    /// Keeps what the inspector holds open on the scene it shows, and has
    /// the computer's browsers tested once, hidden and free, where a scene
    /// could be custom.
    pub(super) fn prepare_custom_form(
        &mut self,
        stage: Stage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if stage != Stage::Scenes {
            return;
        }
        let shown = self.scenes.as_ref().and_then(|view| {
            let plan = view.plan.as_ref()?;
            let index = self.shown_scene_index(&scene_states(view, stage))?;
            let scene = plan.scenes().get(index)?;
            let held = (self.custom_form.as_ref())
                .filter(|form| form.index == index && form.plan == plan.id)
                .map(|form| form.kind);
            // *Custom* picked on a scene lies over what it shows.
            let kind = match self.describing(index) {
                true => CodeKind::Page,
                false => form_kind(scene, held),
            };
            let kept = kind.record(scene).map(|kept| kept.subject().to_owned());
            // A newer Bardo's has nothing to edit.
            let opens = match kind {
                CodeKind::Page => kept.is_some() || self.describing(index),
                CodeKind::Script => true,
            };
            Some(((plan.id, index, kind), kept, opens, view.project.is_ad()))
        });
        let Some((of, kept, opens, ad)) = shown else {
            self.put_custom_away(cx);
            return;
        };
        if !ad {
            crate::browsers::test_once(&self.bardo, cx);
        }
        self.hold_custom_form(of, kept, opens, window, cx);
    }

    /// Has the frames that stand for the plan's clips made: those of scenes
    /// that are only a clip, and both versions of a custom scene, which are
    /// compared even while it shows something else. Once
    /// each time the scenes are read: a screen that asked as it draws would
    /// draw again for every answer, and ask again.
    pub(super) fn want_scene_frames(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.scenes.as_ref() else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let project = view.project.id;
        let frames: Vec<(PathBuf, Duration)> = (view.plan.iter())
            .flat_map(|plan| plan.scenes())
            .flat_map(|scene| {
                let standing = bardo.scene_miniature(project, scene);
                let versions = [ChangeOf::InUse, ChangeOf::Waiting]
                    .into_iter()
                    .filter_map(move |of| custom_frame(bardo, project, scene, of));
                standing
                    .and_then(|(clip, at)| Some((clip, at?)))
                    .into_iter()
                    .chain(versions)
            })
            .collect();
        let bardo = self.bardo.clone();
        self.scene_frames
            .want_frames(frames, &bardo, |this: &mut Self| &mut this.scene_frames, cx);
    }

    /// The picture `scene` shows wherever it is listed: its own, the
    /// preview of found footage (#444), or the frame that stands for its
    /// clip, once it is made.
    pub(super) fn standing_picture(&self, scene: &Scene, cx: &App) -> Option<PathBuf> {
        let project = self.scenes.as_ref()?.project.id;
        let (file, at) = match self.bardo.read(cx).scene_miniature(project, scene) {
            Some((picture, None)) => return Some(picture),
            of_clip => match self.found_preview(scene) {
                Some(preview) => return Some(preview),
                None => of_clip?,
            },
        };
        self.scene_frames.ready_at(Some(&file), at?)
    }

    /// The frame that stands for the clip of a version of custom `scene`,
    /// once it is made.
    pub(super) fn custom_picture(&self, scene: &Scene, of: ChangeOf, cx: &App) -> Option<PathBuf> {
        let project = self.scenes.as_ref()?.project.id;
        let (clip, at) = custom_frame(self.bardo.read(cx), project, scene, of)?;
        self.scene_frames.ready_at(Some(&clip), at)
    }

    /// Whether *Custom* was picked on scene `index`, which is not one yet.
    pub(super) fn custom_form_open(&self, index: usize) -> bool {
        self.custom_form
            .as_ref()
            .is_some_and(|form| form.index == index && form.kind == CodeKind::Page && form.is_new())
    }

    /// Whether the inspector shows scene `index` as a custom one: it is one,
    /// and no other kind is being made of it, or *Custom* was just picked.
    pub(super) fn shows_custom(&self, index: usize, scene: &Scene) -> bool {
        self.custom_form_open(index) || (scene.is_custom_scene() && !self.composed_form_open(index))
    }

    /// Why no custom scene can be written or filmed now, if so.
    fn no_browser(&self, cx: &App) -> Option<Text> {
        crate::browsers::standing(self.bardo.read(cx).film_room().standing())
    }

    /// Why no scene of `kind` can be written now, for what would show its
    /// frames, if so.
    fn no_maker(&self, kind: CodeKind, cx: &App) -> Option<Text> {
        if kind == CodeKind::Page {
            return self.no_browser(cx);
        }
        let three_d = &self.scenes.as_ref()?.three_d;
        let drawing = (three_d.drawing.as_ref()).is_some_and(|job| job.state().is_active());
        (three_d.not_ready.map(super::three_d_scenes::not_ready_said))
            .or_else(|| drawing.then_some(Text::ThreeDWriteLaterDrawing))
    }

    /// Why a paid writing is held back.
    fn writing_held(&self, kind: CodeKind, cx: &App) -> Option<SharedString> {
        self.held(cx).or_else(|| {
            let why = match self.no_maker(kind, cx)? {
                // What it needs, and the way there, is on each scene.
                why if why.has_way_out() => Text::ThreeDNotReady,
                why => why,
            };
            Some(tr(self.bardo.read(cx), why))
        })
    }

    /// `no_maker`, with the way to what it needs.
    fn maker_note(&self, kind: CodeKind, index: usize, cx: &App) -> Option<AnyElement> {
        let why = self.no_maker(kind, cx)?;
        Some(match kind {
            CodeKind::Page => self.browser_note(index, why, cx),
            CodeKind::Script => kit::said(Tone::Info, why, self.bardo.read(cx), cx)
                .text_caption()
                .into_any_element(),
        })
    }

    /// *Custom* among what a scene shows, and under it why it is off.
    pub(super) fn custom_choice(
        &self,
        index: usize,
        scene: &Scene,
        locked: bool,
        cx: &Context<Self>,
    ) -> (super::found_scenes::Offer, Option<AnyElement>) {
        let bardo = self.bardo.read(cx);
        let selected = self.shows_custom(index, scene);
        let keeps = scene.custom().is_some();
        // One made already comes back whatever the browsers do.
        let off = self.no_browser(cx).filter(|_| !selected && !keeps);
        let offer = super::found_scenes::Offer {
            segment: kit::Segment::from(tr(bardo, Text::SceneKindName(SceneKind::Custom)))
                .disabled(off.is_some() || locked)
                .anchor(TourAnchor::Control(Control::SceneCustom)),
            chosen: selected,
            on_pick: Box::new(move |this, window, cx| {
                this.close_new_composed_form(index, cx);
                if keeps {
                    this.custom_action(window, cx, |bardo, id| bardo.turn_custom(id, index));
                } else {
                    this.open_new_custom_form(index, window, cx);
                }
            }),
        };
        let why = off.map(|why| self.browser_note(index, why, cx));
        (offer, why)
    }

    /// Why nothing can be filmed, with the way to the browsers once they
    /// were tested.
    fn browser_note(&self, index: usize, why: Text, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let note = v_flex()
            .gap_1()
            .items_start()
            .child(kit::note_said(why, bardo, cx));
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
        // What it asks to pay for may be of another version from here on.
        self.scenes_ask = None;
        let result = action(self.bardo.read(cx), id);
        self.scenes_error = result.as_ref().err().map(CustomSceneError::message);
        self.load(window, cx);
        cx.notify();
        result.is_ok()
    }

    /// Does something free to a written scene of `kind`.
    fn code_action(
        &mut self,
        kind: CodeKind,
        window: &mut Window,
        cx: &mut Context<Self>,
        page: impl FnOnce(&Bardo, VideoProjectId) -> Result<ScenePlan, CustomSceneError>,
        script: impl FnOnce(&Bardo, VideoProjectId) -> Result<ScenePlan, ThreeDSceneError>,
    ) -> bool {
        match kind {
            CodeKind::Page => self.custom_action(window, cx, page),
            CodeKind::Script => {
                self.stay_on_custom();
                self.scenes_ask = None;
                self.three_d_action(window, cx, script)
            }
        }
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
        (kind, index): (CodeKind, usize),
        change: Option<ChangeOf>,
        consent: BudgetConsent,
        cx: &App,
    ) -> Result<JobId, CustomSceneError> {
        let order = match change {
            None => CustomOrder::Write,
            Some(of) => CustomOrder::Change {
                of,
                note: (self.change_asked((kind, index), of, cx))
                    .ok_or(CustomSceneError::Nothing)?,
            },
        };
        order_writing(self.bardo.read(cx), id, (kind, index), order, consent)
    }

    /// Scene `index` is being written from what it must show, which is
    /// saved: the field closes.
    pub(super) fn custom_write_started(&mut self, index: usize) {
        if let Some(form) = (self.custom_form.as_mut()).filter(|form| form.index == index) {
            form.rewriting = false;
            form.wrong = None;
        }
    }

    /// Keeps the subject typed, which makes the scene custom, and with
    /// `write` writes it.
    fn keep_subject(&mut self, write: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.custom_form.as_mut() else {
            return;
        };
        let (kind, index) = (form.kind, form.index);
        let typed = form.subject.typed(cx);
        let field = form.subject_field();
        form.wrong = SceneSubject::new(&typed).err().map(|error| {
            let why = match error {
                SubjectError::Empty => Text::CustomSubjectEmpty,
                SubjectError::TooLong(_) => Text::CustomTooLong,
            };
            (field, why)
        });
        if form.wrong.is_some() {
            cx.notify();
            return;
        }
        let kept = self.code_action(
            kind,
            window,
            cx,
            |bardo, id| bardo.set_scene_custom(id, index, &typed),
            |bardo, id| bardo.set_scene_written(id, index, &typed),
        );
        if let Some(form) = self.custom_form.as_mut().filter(|_| kept) {
            // Nothing typed is left to cancel.
            form.kept = Some(typed.trim().to_owned());
            self.keep_unsaved(cx);
        }
        if kept && write {
            self.run_scene(
                SceneAction::CustomWrite(kind, index),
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
        let Some(change) = &form.change else {
            return;
        };
        let (kind, index, of) = (form.kind, form.index, change.of);
        let field = form.change_field(change);
        form.wrong = SceneSubject::new(&change.note.typed(cx))
            .err()
            .map(|error| {
                let why = match error {
                    SubjectError::Empty => Text::CustomChangeEmpty,
                    SubjectError::TooLong(_) => Text::CustomTooLong,
                };
                (field, why)
            });
        if form.wrong.is_some() {
            cx.notify();
            return;
        }
        let action = SceneAction::CustomChange(kind, index, of);
        self.run_scene(action, BudgetConsent::Ask, window, cx);
    }

    fn edit_custom_form(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut CustomForm)) {
        if let Some(form) = self.custom_form.as_mut() {
            edit(form);
        }
        cx.notify();
    }

    /// The usual and the most a writing costs, and who checks it.
    fn writing_price(
        &self,
        kind: CodeKind,
        estimate: Option<&WritingEstimate>,
        cx: &App,
    ) -> Option<Price> {
        let checker = Writings::of(self.scenes.as_ref()?, kind).checker;
        let estimate = estimate?;
        written_and_checked_price(
            self.bardo.read(cx),
            &estimate.most,
            Some(estimate.usual.total()),
            checker.map(|checker| model_name(checker.model()).to_owned()),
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
                lead.push(InspectorSection::of([kit::said(
                    Tone::Info,
                    note,
                    bardo,
                    cx,
                )
                .text_caption()
                .into_any_element()]));
            } else {
                rest.extend(self.subject_section((CodeKind::Page, index), None, busy, cx));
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
        lead.extend(self.code_decisions((CodeKind::Page, index), scene, custom, busy, cx));
        if let (Some(used), Some(state)) = (custom.in_use(), state) {
            rest.extend(self.custom_notes(index, used, state, cx));
            rest.extend(self.numbers_section(used, state, cx));
        }
        let subject = self.subject_section((CodeKind::Page, index), Some(custom), busy, cx);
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
            rest.push(self.page_section((CodeKind::Page, index), used, cx));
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
        (CodeKind::ALL.into_iter())
            .filter(|kind| !kind.is_shown(scene))
            .filter_map(|kind| Some((kind, kind.record(scene)?)))
            .flat_map(|(kind, code)| self.code_decisions((kind, index), scene, code, busy, cx))
            .collect()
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
            media = media.body(self.writing_step((CodeKind::Page, index), scene, cx));
        } else if let Some(said) = self.custom_state_said(index, cx) {
            media = media.beside(kit::state(&said, cx));
        }
        let used = scene.custom_scene().and_then(CustomScene::in_use);
        if let Some(used) = used {
            media = media.body(kit::field_note(made_by(bardo, used), cx));
        }
        let change = (used.is_some() && !writing)
            .then(|| self.change_button((CodeKind::Page, index), ChangeOf::InUse, busy, cx))
            .flatten();
        // Three of them are wider than a section's title line.
        let play = self.play(index, scene, ChangeOf::InUse, Text::ComposedPlay, cx);
        let has_play = play.is_some();
        let mut buttons = kit::buttons().children(play.map(kit::line_start));
        if used.is_some() && !writing {
            buttons = buttons
                .children(change.map(|change| kit::line_start_if(!has_play, change)))
                .child(self.rewrite_button(index, busy, cx));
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

    pub(super) fn rewrite_button(&self, index: usize, busy: bool, cx: &Context<Self>) -> Button {
        kit::button(
            ("custom-rewrite", index),
            tr(self.bardo.read(cx), Text::CustomFromScratch),
            kit::Rank::Quiet,
        )
        .disabled(busy)
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.rewrite(window, cx)))
    }

    /// *Ask for a change* of the version `of`. None while the form on screen
    /// is of the scene's other code, nor for a script that came from
    /// elsewhere and never ran here.
    pub(super) fn change_button(
        &self,
        (kind, index): (CodeKind, usize),
        of: ChangeOf,
        busy: bool,
        cx: &Context<Self>,
    ) -> Option<Button> {
        let form = (self.custom_form.as_ref()).filter(|form| form.index == index)?;
        let version = self
            .scene_of(form.plan, index)
            .and_then(|scene| kind.record(scene)?.version(of))?;
        if form.kind != kind || version.from_outside {
            return None;
        }
        let button = kit::button(
            (
                words(kind, "custom-ask-change", "script-ask-change"),
                index * 10 + of as usize,
            ),
            tr(self.bardo.read(cx), Text::CustomAskChange),
            kit::Rank::Quiet,
        );
        Some((button.disabled(busy)).on_click(cx.listener(
            move |this, _: &ClickEvent, window, cx| {
                this.ask_change(of, window, cx);
            },
        )))
    }

    /// What the job at work does to scene `index` now.
    pub(super) fn writing_step(
        &self,
        (kind, index): (CodeKind, usize),
        scene: &Scene,
        cx: &App,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let view = self.scenes.as_ref();
        // The scenes of a job are written in the plan's order.
        let first = view.and_then(|view| {
            let scenes = view.plan.as_ref()?.scenes().len();
            (0..scenes).find(|index| being_written(view, kind, *index))
        });
        let running = (view.and_then(|view| Writings::of(view, kind).writing))
            .is_some_and(|job| job.state() == JobState::Running);
        let said = if first == Some(index) && running {
            step_said(bardo, kind, kind.record(scene))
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

    /// Everything that waits for the user on the page or the script of a
    /// scene, and the change being asked for.
    pub(super) fn code_decisions(
        &self,
        (kind, index): (CodeKind, usize),
        scene: &Scene,
        custom: &CustomScene,
        busy: bool,
        cx: &Context<Self>,
    ) -> Vec<InspectorSection> {
        let Some(view) = self.scenes.as_ref() else {
            return Vec::new();
        };
        let aside = !kind.is_shown(scene);
        let of = (kind, index);
        let aside_title = words(kind, Text::CustomAside, Text::ThreeDAside);
        let mut sections = Vec::new();
        if being_written(view, kind, index) {
            if aside {
                let bardo = self.bardo.read(cx);
                sections.push(
                    InspectorSection::new(tr(bardo, aside_title))
                        .body(self.writing_step(of, scene, cx)),
                );
            }
            return sections;
        }
        if custom.waiting().is_some() {
            sections.push(self.review_section(of, scene, custom, busy, cx));
        }
        if let Some(stop) = custom.writing().map(|writing| writing.stop()) {
            let estimate = match kind {
                CodeKind::Page => view.custom.scene(index).and_then(|s| s.estimate.as_ref()),
                CodeKind::Script => {
                    (view.three_d.written.scene(index)).and_then(|s| s.estimate.as_ref())
                }
            };
            sections.push(self.stopped_section(of, custom, &stop, estimate, busy, cx));
        }
        if custom.attempt().is_some() {
            sections.push(self.attempt_section(of, scene, custom, busy, cx));
        }
        let state = view.custom.scene(index).filter(|_| kind == CodeKind::Page);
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
                let what = section.label.replace(tr(bardo, aside_title));
                section.value = what;
                section.ruled = true;
            }
        }
        sections.extend(self.change_section(of, busy, cx));
        sections
    }

    fn stopped_section(
        &self,
        (kind, index): (CodeKind, usize),
        custom: &CustomScene,
        stop: &WritingStop,
        estimate: Option<&WritingEstimate>,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let writing = custom.writing();
        let (why, detail) = match stop {
            WritingStop::Interrupted => (Text::CustomStoppedInterrupted, None),
            WritingStop::AnswerLost => (Text::CustomStoppedLost, None),
            WritingStop::NotAnswered(detail) => (Text::CustomStoppedNoAnswer, Some(detail)),
            WritingStop::MakerCannotRun(detail) => {
                let why = words(kind, Text::CustomStoppedBrowser, Text::ThreeDStoppedBlender);
                (why, Some(detail))
            }
        };
        let why = kit::said(Tone::Warning, why, bardo, cx).text_caption();
        let mut section = InspectorSection::new(tr(bardo, Text::CustomStateStopped)).body(why);
        if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
            section = section.body(h_flex().child(kit::details(
                (
                    words(kind, "custom-stopped-details", "script-stopped-details"),
                    index,
                ),
                tr(bardo, Text::Details),
                vec![SharedString::from(detail.clone())],
            )));
        }
        let change = writing.and_then(|writing| writing.change());
        if let Some(change) = change {
            let asked = bardo.text_with(Text::CustomChangeAsked, &[("note", &change.note)]);
            section = section.body(kit::field_note(asked, cx));
        }
        // *Write from scratch* saved other words, and was not gone on with.
        if let Some(former) = custom.former_subject() {
            let kept = bardo.text_with(Text::CustomFormerSubject, &[("subject", former)]);
            section = section.body(
                kit::field_note(kept, cx).debug_selector(|| "custom-former-subject".to_owned()),
            );
        }
        // With every answer in, what is left is free.
        let price = self.writing_price(kind, estimate, cx);
        let nothing = words(kind, Text::CustomLeftNothing, Text::ThreeDLeftNothing);
        let left =
            (price.is_none()).then(|| kit::field_note(tr(bardo, nothing), cx).into_any_element());
        let go_on = Action::on(
            (words(kind, "custom-go-on", "script-go-on"), index),
            tr(bardo, Text::CustomGoOn),
            kit::Lead::Decision,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.run_scene(
                    SceneAction::CustomGoOn(kind, index),
                    BudgetConsent::Ask,
                    window,
                    cx,
                );
            }),
        )
        .price(price)
        .disabled(
            self.writing_held(kind, cx)
                .or_else(|| self.waits_for_text(SceneAction::CustomGoOn(kind, index), cx)),
        )
        .held(busy);
        let discard = match custom.has_page() {
            true => Text::CustomDiscardChange,
            false => Text::CustomDiscardWriting,
        };
        let discard = kit::button(
            (
                words(kind, "custom-discard-writing", "script-discard-writing"),
                index,
            ),
            tr(bardo, discard),
            kit::Rank::Quiet,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.code_action(
                kind,
                window,
                cx,
                |bardo, id| bardo.discard_writing(id, index),
                |bardo, id| bardo.discard_script_writing(id, index),
            );
        }));
        section
            .children_body(left)
            .body(kit::buttons().child(kit::paid_action(go_on).beside(discard)))
            .children_body(self.maker_note(kind, index, cx))
    }

    /// Two versions side by side, with the decision between them.
    fn review_section(
        &self,
        (kind, index): (CodeKind, usize),
        scene: &Scene,
        custom: &CustomScene,
        busy: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let aside = !kind.is_shown(scene);
        let shown = |of: ChangeOf, label: Text, play: Text| {
            let (picture, play) = match kind {
                CodeKind::Page => (
                    self.custom_picture(scene, of, cx),
                    self.play(index, scene, of, play, cx),
                ),
                CodeKind::Script => self.script_picture(index, scene, of, play, cx),
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .items_start()
                .child(super::scenes::field_label(tr(bardo, label)))
                .child(
                    div()
                        .w_full()
                        .child(clip_frame(bardo, picture, self.frame(true, cx), cx)),
                )
                .children(play.map(kit::line_start))
        };
        // One alone keeps the size it has beside another, so that the
        // decision stays in view.
        let half = || div().flex_1().min_w_0();
        let current = custom.in_use().is_some().then(|| {
            shown(
                ChangeOf::InUse,
                Text::SceneCurrentImage,
                Text::CustomPlayCurrent,
            )
        });
        let mut section = InspectorSection::new(tr(bardo, Text::CustomReviewTitle));
        let current = match kind {
            CodeKind::Page => {
                let alone = current.is_none();
                let versions = h_flex()
                    .gap_2()
                    .items_start()
                    .children(current)
                    .child(shown(
                        ChangeOf::Waiting,
                        Text::SceneNewImage,
                        Text::CustomPlayNew,
                    ))
                    .when(alone, |row| row.child(half()));
                section = section.body(versions);
                None
            }
            CodeKind::Script => {
                // Its clip comes after the choice: these frames are all
                // there is to judge it by. The one in use follows the
                // buttons, to keep them in view.
                let new = v_flex()
                    .gap_1()
                    .child(super::scenes::field_label(tr(bardo, Text::SceneNewImage)))
                    .children(self.script_frames(scene, ChangeOf::Waiting, cx));
                section = section
                    .body(new)
                    .body(kit::field_note(tr(bardo, Text::ThreeDFramesHint), cx));
                current.map(|current| h_flex().gap_2().items_start().child(current).child(half()))
            }
        };
        if let Some(new) = custom.waiting() {
            if let Some(note) = &new.note {
                let asked = bardo.text_with(Text::CustomChangeAsked, &[("note", note)]);
                section = section.body(kit::field_note(asked, cx));
            }
            section = section.body(kit::field_note(made_by(bardo, new), cx));
            section = section.children_body(findings_list(bardo, &new.findings, cx));
        }
        if aside {
            let hint = words(
                kind,
                Text::CustomReviewAsideHint,
                Text::ThreeDReviewAsideHint,
            );
            section = section.body(kit::field_note(tr(bardo, hint), cx));
        }
        let use_new = kit::button(
            (words(kind, "custom-use-new", "script-use-new"), index),
            tr(bardo, Text::CustomUseNew),
            kit::Lead::Decision,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.code_action(
                kind,
                window,
                cx,
                |bardo, id| bardo.use_new_page(id, index),
                |bardo, id| bardo.use_new_script(id, index),
            );
        }));
        let keep = kit::button(
            (
                words(kind, "custom-keep-current", "script-keep-current"),
                index,
            ),
            tr(bardo, Text::CustomKeepCurrent),
            kit::Rank::Secondary,
        )
        .disabled(busy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.code_action(
                kind,
                window,
                cx,
                |bardo, id| bardo.keep_current_page(id, index),
                |bardo, id| bardo.keep_current_script(id, index),
            );
        }));
        section
            .body(
                kit::buttons()
                    .child(use_new)
                    .child(keep)
                    .children(self.change_button((kind, index), ChangeOf::Waiting, busy, cx)),
            )
            .children_body(current.map(IntoElement::into_any_element))
            .anchor(match kind {
                CodeKind::Page => TourAnchor::Control(Control::SceneCustomClip),
                CodeKind::Script => TourAnchor::Control(Control::SceneThreeDClip),
            })
    }

    /// What did not come out right: its frames, what was wrong, and using
    /// it anyway.
    fn attempt_section(
        &self,
        (kind, index): (CodeKind, usize),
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
        let frames = match kind {
            CodeKind::Page => bardo.attempt_frames(project, scene),
            CodeKind::Script => bardo.script_frames(project, scene, ChangeOf::Attempt),
        };
        section = section.children_body(self.frames_grid(frames, &attempt.frames, cx));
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
                        (
                            words(kind, "custom-use-attempt", "script-use-attempt"),
                            index,
                        ),
                        tr(bardo, Text::CustomUseAnyway),
                        kit::Rank::Secondary,
                    )
                    .disabled(busy)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.code_action(
                                kind,
                                window,
                                cx,
                                |bardo, id| bardo.use_attempt(id, index),
                                |bardo, id| bardo.use_attempt_script(id, index),
                            );
                        },
                    )),
                )
                .children(self.change_button((kind, index), ChangeOf::Attempt, busy, cx));
        } else if attempt.cannot.is_none() {
            let none = words(kind, Text::CustomAttemptNoPage, Text::ThreeDAttemptNoScript);
            section = section.body(kit::field_note(tr(bardo, none), cx));
        }
        section.body(
            buttons.child(
                kit::button(
                    (
                        words(kind, "custom-discard-attempt", "script-discard-attempt"),
                        index,
                    ),
                    tr(bardo, Text::CustomDiscardAttempt),
                    kit::Rank::Quiet,
                )
                .disabled(busy)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.code_action(
                        kind,
                        window,
                        cx,
                        |bardo, id| bardo.discard_attempt(id, index),
                        |bardo, id| bardo.discard_script_attempt(id, index),
                    );
                })),
            ),
        )
    }

    /// Frames of a version, side by side, each with its moment.
    fn frames_grid(
        &self,
        files: Vec<PathBuf>,
        frames: &[AttemptFrame],
        cx: &App,
    ) -> Option<AnyElement> {
        if files.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let upright = self.frame(false, cx).is_upright();
        // Three of a script always stand in one row.
        let columns = if upright || files.len() == 3 { 3 } else { 2 };
        let pictures = files.into_iter().zip(frames).map(|(path, frame)| {
            let at = bardo.seconds(Duration::from_millis(frame.at_ms));
            v_flex()
                .min_w_0()
                .gap_1()
                .child(framed_picture(
                    Some(framed(path, ObjectFit::Contain, upright).into_any_element()),
                    SharedString::default(),
                    self.frame(true, cx),
                    cx,
                ))
                .child(kit::field_note(
                    bardo.text_with(Text::CustomFrameAt, &[("seconds", &at)]),
                    cx,
                ))
        });
        Some(
            (div().grid().grid_cols(columns).gap_2())
                .children(pictures)
                .into_any_element(),
        )
    }

    /// The frames a version of the script of `scene` was accepted on.
    pub(super) fn script_frames(
        &self,
        scene: &Scene,
        of: ChangeOf,
        cx: &App,
    ) -> Option<AnyElement> {
        let version = CodeKind::Script.record(scene)?.version(of)?;
        let files = (self.bardo.read(cx)).script_frames(self.project?, scene, of);
        self.frames_grid(files, &version.frames, cx)
    }

    /// What stands for a version of the script of `scene` beside another:
    /// the clip in use, with playing it, or the middle one of its frames.
    fn script_picture(
        &self,
        index: usize,
        scene: &Scene,
        of: ChangeOf,
        play: Text,
        cx: &App,
    ) -> (Option<PathBuf>, Option<Button>) {
        let bardo = self.bardo.read(cx);
        let Some(project) = self.project else {
            return (None, None);
        };
        let clip = bardo
            .three_d_clip_path(project, scene)
            .filter(|_| of == ChangeOf::InUse && CodeKind::Script.is_shown(scene));
        if let Some(path) = clip {
            let play = kit::button(
                ("three-d-play-current", index),
                tr(bardo, play),
                kit::Rank::Quiet,
            )
            .on_click(move |_, _, cx| cx.open_with_system(&path));
            return (self.standing_picture(scene, cx), Some(play));
        }
        let mut frames = bardo.script_frames(project, scene, of);
        let middle = frames.len() / 2;
        let picture = (middle < frames.len()).then(|| frames.swap_remove(middle));
        (picture, None)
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
                    .body(kit::said(Tone::Danger, why, bardo, cx).text_caption())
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
        (kind, index): (CodeKind, usize),
        busy: bool,
        cx: &Context<Self>,
    ) -> Option<InspectorSection> {
        let form = self
            .custom_form
            .as_ref()
            .filter(|form| form.index == index && form.kind == kind)?;
        let change = form.change.as_ref()?;
        let field = form.change_field(change);
        let bardo = self.bardo.read(cx);
        let estimate = Writings::of(self.scenes.as_ref()?, kind).change;
        let send =
            Action::on(
                ("custom-send-change", index),
                tr(bardo, Text::CustomChangeSend),
                kit::Lead::Decision,
                cx.listener(|this, _: &ClickEvent, window, cx| this.send_change(window, cx)),
            )
            .price(self.writing_price(kind, estimate, cx))
            .disabled(self.writing_held(kind, cx).or_else(|| {
                self.waits_for_text(SceneAction::CustomChange(kind, index, change.of), cx)
            }))
            .held(busy);
        let body = v_flex()
            .relative()
            .gap_2()
            .child(kit::text_area(&change.note.text).called(tr(bardo, Text::CustomChangeLabel)))
            .children((form.wrong_with(field)).map(|wrong| kit::field_refusal(wrong, bardo, cx)))
            .child(kit::field_note(tr(bardo, Text::CustomChangeHint), cx))
            .child(
                kit::buttons()
                    .child(kit::paid_action(send).beside(self.cancel_button(
                        ("custom-cancel-change", index),
                        field,
                        cx,
                    )))
                    .children(
                        (change.edited(cx)).then(|| self.unsaved_chip("custom-change-unsaved", cx)),
                    ),
            )
            .children(self.maker_note(kind, index, cx))
            .child(kit::reveal_once(
                Rc::clone(&form.reveal),
                Some(&self.inspector_scroll),
            ));
        // Its field stands under every version, and opens by itself.
        let label = bardo.text(Text::CustomChangeLabel);
        let label = match self.change_version(change, index) {
            Some(version) => format!("{label} · {}", bardo.text(version)),
            None => label.into_owned(),
        };
        Some(InspectorSection::new(label).body(body))
    }

    /// *Cancel*, of the field that holds `field`.
    fn cancel_button(
        &self,
        id: (&'static str, usize),
        field: TypedText,
        cx: &Context<Self>,
    ) -> Button {
        kit::button(
            id,
            tr(self.bardo.read(cx), Text::CustomCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.cancel_custom_text(field, cx);
        }))
    }

    /// What the scene must show: a field while nothing is written of it, or
    /// it is written from scratch, with what writing costs; else its words.
    pub(super) fn subject_section(
        &self,
        (kind, index): (CodeKind, usize),
        custom: Option<&CustomScene>,
        busy: bool,
        cx: &Context<Self>,
    ) -> Option<InspectorSection> {
        let form = self
            .custom_form
            .as_ref()
            .filter(|form| form.index == index && form.kind == kind)?;
        let view = self.scenes.as_ref()?;
        let anchor = match kind {
            CodeKind::Page => TourAnchor::Control(Control::SceneCustomWrite),
            CodeKind::Script => TourAnchor::Control(Control::SceneThreeDWrite),
        };
        let bardo = self.bardo.read(cx);
        let started = custom.is_some_and(is_started);
        let edited = form.subject_edited(cx);
        let title = InspectorSection::new(tr(bardo, Text::CustomSubject)).beside(guide::info(
            bardo,
            ("custom-info", index),
            tr(
                bardo,
                words(kind, Text::CustomSceneHint, Text::ThreeDWrittenHint),
            ),
            match kind {
                CodeKind::Page => guide::refs::SCENES_CUSTOM,
                CodeKind::Script => guide::refs::SCENES_THREE_D_WRITTEN,
            },
        ));
        let being_written = being_written(view, kind, index);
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
            return Some(section.ruled().anchor(anchor));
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
        .price(self.writing_price(kind, Writings::of(view, kind).whole, cx))
        .disabled(self.writing_held(kind, cx))
        .held(busy);
        let mut buttons = kit::buttons().child(kit::paid_action(write));
        // One saved as it reads has nothing left to save.
        let saves = !started && (form.is_new() || edited);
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
        // A 3D scene that was never written has nothing to go back to here.
        let closes = form.is_new() && kind == CodeKind::Page;
        if closes || form.rewriting || edited {
            let field = form.subject_field();
            buttons = buttons.child(self.cancel_button(("custom-cancel", index), field, cx));
        }
        buttons = buttons.children(edited.then(|| self.unsaved_chip("custom-unsaved", cx)));
        let wrong = form.wrong_with(form.subject_field());
        let after = match started {
            true => Some(Text::CustomFromScratchHint),
            false => saves.then_some(words(
                kind,
                Text::CustomWriteLaterHint,
                Text::ThreeDWriteLaterHint,
            )),
        };
        let body = v_flex()
            .relative()
            .gap_2()
            .child(kit::text_area(&form.subject.text).called(tr(bardo, Text::CustomSubject)))
            .children(wrong.map(|wrong| kit::field_refusal(wrong, bardo, cx)))
            .child(kit::field_note(
                tr(
                    bardo,
                    words(
                        kind,
                        Text::CustomSubjectHint,
                        Text::ThreeDWrittenSubjectHint,
                    ),
                ),
                cx,
            ))
            .child(buttons)
            .children(after.map(|after| kit::note_said(after, bardo, cx)))
            .children(self.maker_note(kind, index, cx))
            .child(kit::reveal_once(
                Rc::clone(&form.reveal),
                Some(&self.inspector_scroll),
            ));
        Some(title.body(body).ruled().anchor(anchor))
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
                    kit::said(Tone::Info, text, bardo, cx)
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
    pub(super) fn page_section(
        &self,
        (kind, index): (CodeKind, usize),
        used: &PageVersion,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let form =
            (self.custom_form.as_ref()).filter(|form| form.index == index && form.kind == kind);
        let open = form.is_some_and(|form| form.page_open);
        let copied = form.is_some_and(|form| form.copied);
        let page = SharedString::from(used.page.clone());
        let text = page.to_string();
        let (title, hint) = match kind {
            CodeKind::Page => (Text::CustomPageText, Text::CustomPageTextHint),
            CodeKind::Script => (Text::ThreeDScriptText, Text::ThreeDScriptTextHint),
        };
        let mut section = InspectorSection::new(tr(bardo, title))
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
            .body(kit::field_note(tr(bardo, hint), cx));
        if open {
            section = section.body(
                kit::well(cx)
                    .id(("custom-page-text", index))
                    .max_h(kit::fixed(PAGE_TEXT))
                    .scrolls_y()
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
    /// The first leads where `leads`, and says its price.
    pub(super) fn custom_tools(&self, leads: bool, cx: &Context<Self>) -> Vec<Action> {
        let Some(view) = self.scenes.as_ref().filter(|view| !view.is_busy()) else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        let film = view.custom.holds();
        let film = film.to_film + film.not_filmed;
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
        // One kind leads, and the other waits beside it.
        let page_waits = !view.custom.to_write.is_empty();
        let script = self.write_all_action(CodeKind::Script, leads && !page_waits, cx);
        let page = self.write_all_action(CodeKind::Page, leads, cx);
        (film.into_iter()).chain(script).chain(page).collect()
    }

    /// *Write custom scenes (n)*, or *Write 3D scenes (n)*.
    fn write_all_action(&self, kind: CodeKind, leads: bool, cx: &Context<Self>) -> Option<Action> {
        let all = Writings::of(self.scenes.as_ref()?, kind);
        let n = all.to_write.len();
        if n == 0 {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let (id, text, anchor) = match kind {
            CodeKind::Page => (
                "write-custom-scenes",
                Text::CustomWriteAll,
                TourAnchor::Control(Control::ScenesWriteCustom),
            ),
            CodeKind::Script => (
                "write-3d-scenes",
                Text::ThreeDWriteAll,
                TourAnchor::Control(Control::ScenesWriteThreeD),
            ),
        };
        Some(
            Action::on(
                id,
                bardo.text_with(text, &[("n", &n.to_string())]),
                kit::lead_if(leads, kit::Lead::NextStep),
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_scene(
                        SceneAction::WriteCustom(kind),
                        BudgetConsent::Ask,
                        window,
                        cx,
                    );
                }),
            )
            .price(self.writing_price(kind, all.estimate, cx))
            .anchor(anchor)
            .disabled(
                self.writing_held(kind, cx)
                    .or_else(|| self.waits_for_text(SceneAction::WriteCustom(kind), cx)),
            ),
        )
    }

    /// The jobs that write and film custom scenes, with *Stop* while one is
    /// at work, why one stopped while scenes still wait for it, and the
    /// scenes whose answer was lost.
    pub(super) fn custom_jobs(&self, cx: &Context<Self>) -> Vec<Notice> {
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
            (
                "three-d-writing",
                view.three_d.written.writing.as_ref(),
                Text::ThreeDWritingRuns,
                Text::ThreeDWritingStopped,
                !view.three_d.written.to_write.is_empty(),
            ),
        ];
        let mut notices: Vec<Notice> = jobs
            .into_iter()
            .filter_map(|(id, job, runs, over, waits)| {
                self.custom_job(id, job?, (runs, over), waits, cx)
            })
            .collect();
        let lost = (CodeKind::ALL.into_iter())
            .filter_map(|kind| Writings::of(view, kind).estimate)
            .map(|estimate| estimate.lost)
            .sum::<usize>();
        if lost > 0 && !view.is_busy() {
            let said = match lost {
                1 => tr(bardo, Text::CustomLostOne),
                _ => bardo
                    .text_with(Text::CustomLostMany, &[("n", &lost.to_string())])
                    .into(),
            };
            notices.push(Notice::new(
                "custom-lost",
                Tone::Warning,
                bardo.text_with(Text::AttentionCustomLost, &[("n", &lost.to_string())]),
                said,
            ));
        }
        notices
    }

    fn custom_job(
        &self,
        id: &'static str,
        job: &Job,
        (runs, over): (Text, Text),
        waits: bool,
        cx: &Context<Self>,
    ) -> Option<Notice> {
        let bardo = self.bardo.read(cx);
        if job.state().is_active() {
            let of = job.id();
            let says = format!("{} {}%", bardo.text(runs), job.progress().permille() / 10);
            return Some(
                Notice::brief(id, Tone::Info, says)
                    .working()
                    .action(Action::on(
                        id,
                        tr(bardo, Text::CustomJobCancel),
                        kit::Rank::Quiet,
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            // One already over has nothing to stop.
                            let _ = this.bardo.read(cx).cancel_job(of);
                            this.load(window, cx);
                            cx.notify();
                        }),
                    )),
            );
        }
        let failure = job.failure().filter(|_| waits)?;
        if job.state() != JobState::Failed {
            return None;
        }
        Some(Notice::failed(id, tr(bardo, over), Some(failure), bardo))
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
    Some((path, clip.settled_at()))
}

/// Does `order` on scene `index`.
pub(super) fn order_writing(
    bardo: &Bardo,
    id: VideoProjectId,
    (kind, index): (CodeKind, usize),
    order: CustomOrder,
    consent: BudgetConsent,
) -> Result<JobId, CustomSceneError> {
    match kind {
        CodeKind::Page => bardo.write_custom_scene(id, index, order, consent),
        CodeKind::Script => bardo.write_three_d_scene(id, index, order, consent),
    }
}

fn clip_frame(bardo: &Bardo, picture: Option<PathBuf>, frame: Frame, cx: &App) -> AnyElement {
    let picture =
        picture.map(|path| framed(path, ObjectFit::Contain, frame.is_upright()).into_any_element());
    framed_picture(picture, tr(bardo, Text::CustomNoClip), frame, cx)
}

/// What a writing does now, or did last.
fn step_said(bardo: &Bardo, kind: CodeKind, custom: Option<&CustomScene>) -> SharedString {
    let writing = custom.and_then(CustomScene::writing);
    let step = writing.map_or(WritingStep::Write, |writing| writing.next());
    let done = writing.map_or(0, |writing| writing.corrections());
    let n = |text: Text, n: u8| bardo.text_with(text, &[("n", &n.to_string())]).into();
    match step {
        WritingStep::Write => tr(
            bardo,
            words(kind, Text::CustomStepWrite, Text::ThreeDStepWrite),
        ),
        WritingStep::Check | WritingStep::Over if done == 0 => tr(
            bardo,
            words(kind, Text::CustomStepCheck, Text::ThreeDStepCheck),
        ),
        WritingStep::Check | WritingStep::Over => n(Text::CustomStepCheckAgain, done),
        WritingStep::Correct => n(Text::CustomStepCorrect, done + 1),
        WritingStep::Clip => tr(bardo, Text::CustomStepClip),
    }
}

/// Who wrote a page, who checked it when that was another model, with how
/// many corrections, and what filmed it.
pub(super) fn made_by(bardo: &Bardo, page: &PageVersion) -> SharedString {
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
pub(super) fn findings_list(
    bardo: &Bardo,
    findings: &[CodeFinding],
    cx: &App,
) -> Option<AnyElement> {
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
        CodeFinding::OneColour { milliseconds } => {
            let at = bardo.seconds(Duration::from_millis(*milliseconds));
            bardo.text_with(Text::ThreeDFindingOneColour, &[("seconds", &at)])
        }
        CodeFinding::Still => bardo.text(Text::ThreeDFindingStill).into_owned(),
        CodeFinding::Heavy { triangles } => bardo.text_with(
            Text::ThreeDFindingHeavy,
            &[("n", &bardo.compact_count(*triangles))],
        ),
        CodeFinding::Slow { seconds } => {
            let took = bardo.text_with(Text::EditorSeconds, &[("n", &seconds.to_string())]);
            bardo.text_with(Text::ThreeDFindingSlow, &[("seconds", &took)])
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
