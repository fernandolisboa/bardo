//! 3D scenes on the Scenes stage (#735): what a scene is made of, its map
//! from above or its 3D model as Blender sees it, where places are marked,
//! the form, and what starts a drawing, with the time it takes said first.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use bardo_app::bardo_domain::{
    BasisDetail, ChangeOf, DrawFinish, HitGrid, Job, JobState, MAP_LIMITS, Make, MapCamera,
    MapColours, ModelAction, ModelFacts, ModelLight, NotDrawnWhy, ReliefMap, Scene, SceneKind,
    ScenePlanId, SceneText, StoredThreeDScene, ThreeDScene, ThreeDState, TypedText, UiLanguage,
    UnsavedText, UnseenPlaces, VideoProjectId,
};
use bardo_app::{
    Bardo, CodeKind, Control, MapPreview, ModelFileDraft, NotReady, Place, Text, ThreeDCue,
    ThreeDDraft, ThreeDField, ThreeDHold, ThreeDProblems, ThreeDSceneError, ThreeDSceneView,
    ThreeDValue, ThreeDWork, TourAnchor, place_on_map, point_on_map, scene_states,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, MouseButton, MouseDownEvent, ObjectFit,
    PathPromptOptions, Pixels, RenderImage, SharedString, Subscription, Window, div, img, relative,
};

use super::composed_scenes::{entry_name, render_image};
use super::custom_scenes::{findings_list, made_by};
use super::scenes::{framed, framed_picture};
use super::{ProjectsScreen, scene_chat};
use crate::appearance::look;
use crate::guide;
use crate::kit::{self, TextRoles as _, Tone};
use crate::parts::{Action, FieldHint, FormField, FormGroup, InspectorSection, Notice, State};
use crate::shell::tr;
use bardo_app::Stage;

/// The side of the map from above, in pixels.
const MAP_SIDE: u32 = 640;

/// How wide an upright picture of a 3D model is shown.
const UPRIGHT_WIDTH: f32 = 220.;

/// The form of the 3D scene the inspector shows.
pub(super) struct ThreeDForm {
    pub index: usize,
    plan: ScenePlanId,
    /// As the scene keeps it.
    saved: ThreeDDraft,
    pub(super) draft: ThreeDDraft,
    pub(super) inputs: HashMap<ThreeDField, Entity<InputState>>,
    subscriptions: HashMap<ThreeDField, Subscription>,
    /// What the word being picked is of, and the value whose entry is.
    picking: Option<ThreeDCue>,
    choosing: Option<ThreeDValue>,
    /// What the next press on the picture places.
    marking: Option<ThreeDField>,
    /// *Save* was pressed with something wrong: every problem shows.
    tried: bool,
    show_refusal: Rc<Cell<bool>>,
    preview: Preview,
    /// Where each place of the 3D model's picture is, by the picture's file.
    hits: Option<(PathBuf, HitGrid)>,
    /// The last press on the 3D model's picture was beside it.
    missed: bool,
    /// Marking started: the picture comes into view once.
    show_picture: Rc<Cell<bool>>,
    /// Where the picture that is marked on was drawn last.
    drawn: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// That the user may use the file about to come in is ticked.
    confirmed: bool,
    importing: bool,
    import_error: Option<Text>,
}

/// The map from above.
#[derive(Default)]
struct Preview {
    /// What it shows, or is being drawn for.
    of: Option<MapPreview>,
    image: Option<Arc<RenderImage>>,
    /// The places on it the video does not show when they are due.
    unseen: UnseenPlaces,
    drawing: bool,
    failed: bool,
}

impl ThreeDForm {
    fn new(index: usize, plan: ScenePlanId, saved: ThreeDDraft, draft: ThreeDDraft) -> Self {
        Self {
            index,
            plan,
            saved,
            draft,
            inputs: HashMap::new(),
            subscriptions: HashMap::new(),
            picking: None,
            choosing: None,
            marking: None,
            tried: false,
            show_refusal: Rc::default(),
            preview: Preview::default(),
            hits: None,
            missed: false,
            show_picture: Rc::default(),
            drawn: Rc::default(),
            confirmed: false,
            importing: false,
            import_error: None,
        }
    }

    pub(super) fn field(&self) -> TypedText {
        TypedText::Scene(self.plan, self.index, SceneText::ThreeD)
    }

    pub(super) fn unsaved(&self) -> Option<UnsavedText> {
        (self.draft != self.saved).then(|| UnsavedText {
            text: self.draft.to_text(),
            over: self.saved.to_text(),
        })
    }

    fn changed(&self, make: Make) -> bool {
        !self.draft.same(make, &self.saved)
    }

    /// Every input goes back to what the draft says.
    fn refill(&mut self) {
        self.inputs.clear();
        self.subscriptions.clear();
    }

    fn close_pickers(&mut self) {
        self.picking = None;
        self.choosing = None;
        self.marking = None;
        self.missed = false;
    }
}

fn make_name(make: Make) -> Text {
    match make {
        Make::Map => Text::ThreeDMakeMap,
        Make::Model => Text::ThreeDMakeModel,
        Make::Written => Text::ThreeDMakeWritten,
    }
}

/// What a 3D scene is, where a list has no other words for it.
pub(crate) fn three_d_detail(bardo: &Bardo, scene: &Scene) -> Option<SharedString> {
    bardo.three_d_said(scene).map(SharedString::from)
}

/// A length as it reads best: *35 mm*, *1.2 m*, *140 m*.
fn size_said(bardo: &Bardo, facts: &ModelFacts) -> String {
    let longest = facts.size_mm.into_iter().max().unwrap_or(0) as f64;
    match longest {
        ..10.0 => format!("{longest:.0} mm"),
        ..1_000.0 => format!("{:.0} cm", longest / 10.0),
        ..10_000.0 => bardo.localized_decimal(&format!("{:.1}", longest / 1_000.0)) + " m",
        ..1_000_000.0 => format!("{:.0} m", longest / 1_000.0),
        _ => format!("{:.0} km", longest / 1_000_000.0),
    }
}

fn lacks_of(draft: &ThreeDDraft, problems: ThreeDProblems, tried: bool) -> ThreeDProblems {
    if tried {
        return problems;
    }
    // Before *Save*, what is still to fill in is not wrong yet, nor is a
    // place still being typed.
    ThreeDProblems {
        fields: (problems.fields.into_iter())
            .filter(|(field, problem)| {
                !draft.text(*field).trim().is_empty()
                    && *problem != Text::ThreeDPlaceUnknown
                    && *problem != Text::ThreeDLabelUnmarked
            })
            .collect(),
        form: problems.form,
    }
}

impl ProjectsScreen {
    /// The 3D scene the inspector shows, when this Bardo reads it.
    fn shown_three_d(&self, stage: Stage) -> Option<(usize, ScenePlanId, &ThreeDScene)> {
        let view = self.scenes.as_ref()?;
        let plan = view.plan.as_ref()?;
        let index = self.shown_scene_index(&scene_states(view, stage))?;
        let scene = plan.scenes().get(index)?;
        (scene.is_three_d_scene())
            .then(|| scene.three_d_scene())
            .flatten()
            .map(|kept| (index, plan.id, kept))
    }

    /// Keeps the form on the 3D scene the inspector shows: what is typed
    /// stays when the scene changes under it, and is kept when another
    /// scene is shown.
    pub(super) fn prepare_three_d_form(
        &mut self,
        stage: Stage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if stage != Stage::Scenes {
            return;
        }
        let shown = self.shown_three_d(stage);
        let Some((index, plan, now)) =
            shown.map(|(index, plan, kept)| (index, plan, ThreeDDraft::of(kept)))
        else {
            self.put_three_d_away(cx);
            return;
        };
        let here = (self.three_d_form.as_ref())
            .is_some_and(|form| (form.index, form.plan) == (index, plan));
        if here {
            if let Some(form) = self.three_d_form.as_mut().filter(|form| form.saved != now) {
                for make in Make::ALL {
                    if !form.changed(make) {
                        form.draft.take(make, &now);
                    }
                }
                form.saved = now;
                form.refill();
            }
        } else {
            self.put_three_d_away(cx);
            let field = TypedText::Scene(plan, index, SceneText::ThreeD);
            let kept = (self.unsaved.kept(field)).and_then(|kept| ThreeDDraft::read(&kept.text));
            let draft = kept.unwrap_or_else(|| now.clone());
            self.three_d_form = Some(ThreeDForm::new(index, plan, now, draft));
            self.unsaved.touched();
        }
        self.sync_three_d_inputs(window, cx);
        self.draw_map_preview(cx);
        self.read_model_hits(cx);
    }

    pub(super) fn put_three_d_away(&mut self, cx: &mut Context<Self>) {
        if self.three_d_form.is_some() {
            self.keep_unsaved(cx);
            self.drop_three_d_form(cx);
        }
    }

    pub(super) fn drop_three_d_form(&mut self, cx: &mut Context<Self>) {
        let form = self.three_d_form.take();
        if let Some(image) = form.and_then(|form| form.preview.image) {
            cx.drop_image(image, None);
        }
    }

    pub(super) fn leave_replanned_three_d(
        &mut self,
        now: Option<ScenePlanId>,
        cx: &mut Context<Self>,
    ) {
        if (self.three_d_form.as_ref()).is_some_and(|form| Some(form.plan) != now) {
            self.put_three_d_away(cx);
        }
    }

    /// Whether what is typed for the 3D scene at `index` has a form to be
    /// in: the scene is there, and is one.
    pub(super) fn has_three_d_form(&self, plan: ScenePlanId, index: usize) -> bool {
        (self.scene_of(plan, index))
            .is_some_and(|scene| scene.is_three_d_scene() && scene.three_d_scene().is_some())
    }

    fn sync_three_d_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(make) = self.three_d_make() else {
            return;
        };
        let Some(form) = self.three_d_form.as_mut() else {
            return;
        };
        let fields = form.draft.fields(make);
        form.inputs.retain(|field, _| fields.contains(field));
        form.subscriptions.retain(|field, _| fields.contains(field));
        for field in fields {
            if form.inputs.contains_key(&field) {
                continue;
            }
            let text = form.draft.text(field).to_owned();
            let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
            let typing = cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        let text = input.read(cx).value().to_string();
                        this.edit_three_d(cx, |form| form.draft.set_text(field, text));
                    }
                },
            );
            form.inputs.insert(field, input);
            form.subscriptions.insert(field, typing);
        }
    }

    fn three_d_make(&self) -> Option<Make> {
        let form = self.three_d_form.as_ref()?;
        let scene = self.scene_of(form.plan, form.index)?;
        Some(scene.three_d_scene()?.make())
    }

    fn edit_three_d(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut ThreeDForm)) {
        if let Some(form) = self.three_d_form.as_mut() {
            edit(form);
        }
        self.unsaved.touched();
        cx.notify();
    }

    /// Draws the map from above, off the window's thread, when what it
    /// shows changed and its ground is here.
    fn draw_map_preview(&mut self, cx: &mut Context<Self>) {
        if self.three_d_make() != Some(Make::Map) {
            return;
        }
        let (Some(project), Some(form)) = (self.project, self.three_d_form.as_mut()) else {
            return;
        };
        let index = form.index;
        let map = form.draft.preview_map();
        let wanted = map.and_then(|map| {
            let preview = self.bardo.read(cx).map_preview(project, index, &map);
            preview.ok().flatten()
        });
        if form.preview.of == wanted {
            return;
        }
        form.preview.of = wanted.clone();
        form.preview.failed = false;
        form.preview.drawing = wanted.is_some();
        let Some(wanted) = wanted else {
            if let Some(old) = form.preview.image.take() {
                cx.drop_image(old, None);
            }
            return;
        };
        cx.spawn(async move |this, cx| {
            let drawn = wanted.clone();
            let frame = cx
                .background_executor()
                .spawn(async move { drawn.draw(MAP_SIDE) })
                .await;
            this.update(cx, |this, cx| {
                let Some(form) = this.three_d_form.as_mut() else {
                    return;
                };
                // Another was asked for meanwhile.
                if form.index != index || form.preview.of.as_ref() != Some(&wanted) {
                    return;
                }
                form.preview.drawing = false;
                let (frame, unseen) = match frame {
                    Ok(drawn) => (Some(drawn.picture), drawn.unseen),
                    Err(_) => (None, UnseenPlaces::default()),
                };
                form.preview.unseen = unseen;
                match frame.and_then(render_image) {
                    Some(image) => {
                        if let Some(old) = form.preview.image.replace(image) {
                            cx.drop_image(old, None);
                        }
                    }
                    None => form.preview.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads where each place of the 3D model's picture is, once a picture.
    fn read_model_hits(&mut self, cx: &App) {
        let Some((project, form)) = self.project.zip(self.three_d_form.as_ref()) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let scene = self.scene_of(form.plan, form.index);
        let path = scene.and_then(|scene| bardo.model_look_path(project, scene));
        if path.as_ref() == form.hits.as_ref().map(|(path, _)| path) {
            return;
        }
        let grid = scene.and_then(|scene| bardo.model_hits(project, scene));
        if let Some(form) = self.three_d_form.as_mut() {
            form.hits = path.zip(grid);
        }
    }

    /// Does something to a 3D scene and says what went wrong. The scene
    /// stays on screen, though nothing of it may be left to do.
    pub(super) fn three_d_action<T>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&Bardo, VideoProjectId) -> Result<T, ThreeDSceneError>,
    ) -> bool {
        let Some(id) = self.project else {
            return false;
        };
        if let Some(form) = &self.three_d_form {
            self.selected_scene = Some(form.index);
        }
        let result = action(self.bardo.read(cx), id);
        self.scenes_error = result.as_ref().err().map(ThreeDSceneError::message);
        self.load(window, cx);
        cx.notify();
        result.is_ok()
    }

    /// *3D* among what a scene shows: offered once a Blender passed its
    /// test, and for a scene that has something of one already.
    pub(super) fn three_d_choice(
        &self,
        index: usize,
        scene: &Scene,
        chosen: bool,
        locked: bool,
        cx: &App,
    ) -> Option<super::found_scenes::Offer> {
        let view = self.scenes.as_ref()?;
        if !view.three_d.offered && scene.three_d().is_none() {
            return None;
        }
        let make = scene.three_d_scene().map(ThreeDScene::make);
        Some(super::found_scenes::Offer {
            segment: kit::Segment::from(tr(
                self.bardo.read(cx),
                Text::SceneKindName(SceneKind::ThreeD),
            ))
            .disabled(locked)
            .anchor(TourAnchor::Control(Control::SceneThreeD)),
            chosen,
            on_pick: Box::new(move |this, window, cx| {
                this.close_new_composed_form(index, cx);
                this.put_new_custom_aside(index, cx);
                this.selected_scene = Some(index);
                this.three_d_action(window, cx, |bardo, id| {
                    bardo.turn_three_d(id, index, make.unwrap_or_default())
                });
            }),
        })
    }

    /// *Save*: what the form holds becomes the scene's. Whether it did.
    fn save_three_d(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((make, form)) = self.three_d_make().zip(self.three_d_form.as_ref()) else {
            return false;
        };
        let (index, plan) = (form.index, form.plan);
        let kept =
            (self.scene_of(plan, index)).and_then(|scene| scene.three_d_scene()?.model().cloned());
        let saved = match (make, kept) {
            (Make::Map, _) => form.draft.to_map().map(|map| {
                self.three_d_action(window, cx, |bardo, id| bardo.set_scene_map(id, index, map))
            }),
            (Make::Model, Some(kept)) => form.draft.to_model(&kept).map(|shot| {
                self.three_d_action(window, cx, |bardo, id| {
                    bardo.set_scene_model(id, index, shot)
                })
            }),
            // What a written scene must show has a form of its own.
            (Make::Model, None) | (Make::Written, _) => Ok(false),
        };
        let now = self.scene_of(plan, index).and_then(Scene::three_d_scene);
        let now = now.map(ThreeDDraft::of);
        if let Some(form) = self.three_d_form.as_mut() {
            form.tried = saved.is_err();
            form.show_refusal.set(saved.is_err());
            if let (Ok(true), Some(now)) = (&saved, now) {
                form.draft.take(make, &now);
                form.saved = now;
                form.close_pickers();
                form.refill();
            }
        }
        self.keep_unsaved(cx);
        cx.notify();
        saved == Ok(true)
    }

    /// Saves what the form holds, when it holds something, and then does
    /// `action`: nothing is drawn or fetched from what was there before.
    fn save_then<T>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&Bardo, VideoProjectId) -> Result<T, ThreeDSceneError>,
    ) {
        let changed = (self.three_d_make().zip(self.three_d_form.as_ref()))
            .is_some_and(|(make, form)| form.changed(make));
        if !changed || self.save_three_d(window, cx) {
            self.three_d_action(window, cx, action);
        }
    }

    fn cancel_three_d(&mut self, make: Make, cx: &mut Context<Self>) {
        if let Some(form) = self.three_d_form.as_mut() {
            let saved = form.saved.clone();
            form.draft.take(make, &saved);
            form.tried = false;
            form.close_pickers();
            form.refill();
        }
        self.keep_unsaved(cx);
        cx.notify();
    }

    fn choose_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.three_d_form.as_ref().map(ThreeDForm::field) else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::ThreeDModelChoose)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.scenes_error = Some(Text::FileDialogFailed);
                        cx.notify();
                    });
                    return;
                }
                Ok(Ok(None)) | Err(_) => None,
            };
            let Some(path) = path else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                // Another scene was opened meanwhile: it is not its file.
                if (this.three_d_form.as_ref()).is_some_and(|form| form.field() == asked) {
                    this.take_model_file(path, cx);
                }
            });
        })
        .detach();
    }

    /// A file was chosen: what is declared of it comes next.
    pub(super) fn take_model_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.edit_three_d(cx, |form| {
            form.draft.file = Some(match form.draft.file.take() {
                // Another file under the same words.
                Some(typed) => ModelFileDraft { path, ..typed },
                None => ModelFileDraft::new(path),
            });
            form.confirmed = false;
            form.import_error = None;
        });
    }

    fn import_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(project), Some(form)) = (self.project, self.three_d_form.as_mut()) else {
            return;
        };
        let (index, plan, field) = (form.index, form.plan, form.field());
        let Some(file) = form.draft.file.clone().filter(|_| !form.importing) else {
            return;
        };
        let import = match self.bardo.read(cx).model_import(project) {
            Ok(import) => import,
            Err(error) => {
                form.import_error = Some(error.message());
                cx.notify();
                return;
            }
        };
        form.importing = true;
        form.import_error = None;
        let declared = file.declaration(form.confirmed);
        cx.spawn_in(window, async move |this, cx| {
            let bringing = import.clone();
            let brought = cx
                .background_executor()
                .spawn(async move { bringing.run(&file.path, &declared) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let result = brought.map_err(|error| error.message()).and_then(|model| {
                    // The scenes were planned again: no scene is waiting.
                    let now = (this.bardo.read(cx).scenes(project).ok())
                        .and_then(|view| Some(view.plan?.id));
                    if now != Some(plan) {
                        import.undo(&model);
                        return Err(Text::ThreeDNothing);
                    }
                    (this.bardo.read(cx))
                        .take_scene_model(project, index, model)
                        .map_err(|error| error.message())
                });
                this.load(window, cx);
                this.took_model(field, (plan, index), result.err(), cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn took_model(
        &mut self,
        field: TypedText,
        (plan, index): (ScenePlanId, usize),
        error: Option<Text>,
        cx: &mut Context<Self>,
    ) {
        let now = (self.scene_of(plan, index))
            .and_then(Scene::three_d_scene)
            .cloned();
        if let Some(form) = (self.three_d_form.as_mut()).filter(|form| form.field() == field) {
            form.importing = false;
            form.import_error = error;
            if let (None, Some(now)) = (error, now) {
                form.draft.took_model(&now);
                form.saved = ThreeDDraft::of(&now);
                form.close_pickers();
                form.refill();
            }
        } else if let (None, Some(now)) = (error, now) {
            // Its scene is not on screen: what is kept of it follows.
            let kept = self.unsaved.kept(field).cloned();
            let draft = kept.and_then(|kept| ThreeDDraft::read(&kept.text));
            if let Some(mut draft) = draft {
                draft.took_model(&now);
                let saved = ThreeDDraft::of(&now);
                let text = (draft != saved).then(|| UnsavedText {
                    text: draft.to_text(),
                    over: saved.to_text(),
                });
                self.keep_text(field, text);
            }
        }
        self.keep_unsaved(cx);
        cx.notify();
    }

    /// Where scene `index` stands as a 3D scene, in a word; `None` when
    /// nothing of it waits, or it is another kind.
    pub(super) fn three_d_state_said(&self, index: usize, cx: &App) -> Option<State> {
        (self.script_aside_state(index, cx)).or_else(|| self.three_d_own_state(index, cx))
    }

    /// What a script left on a scene that shows something else now.
    fn script_aside_state(&self, index: usize, cx: &App) -> Option<State> {
        let view = self.scenes.as_ref()?;
        let scene = view.plan.as_ref()?.scenes().get(index)?;
        let code =
            (CodeKind::Script.record(scene)).filter(|_| !CodeKind::Script.is_shown(scene))?;
        let writing = (view.three_d.written.scene(index)).is_some_and(|s| s.being_written);
        let (tone, text) = match () {
            () if writing => (Tone::Info, Text::CustomStateWriting),
            () if code.writing().is_some() => (Tone::Warning, Text::ThreeDAsideStopped),
            () if code.waiting().is_some() => (Tone::Info, Text::ThreeDAsideReview),
            () if code.attempt().is_some() => (Tone::Warning, Text::ThreeDAsideAttempt),
            () => return None,
        };
        Some(State::toned(tone, tr(self.bardo.read(cx), text)))
    }

    /// Where scene `index` stands as what it shows now.
    fn three_d_own_state(&self, index: usize, cx: &App) -> Option<State> {
        let view = self.scenes.as_ref()?;
        let scene = view.plan.as_ref()?.scenes().get(index)?;
        let code = (CodeKind::Script.record(scene)).filter(|_| CodeKind::Script.is_shown(scene));
        let attempt = code.is_some_and(|code| code.attempt().is_some());
        let writing = code.is_some()
            && (view.three_d.written.scene(index)).is_some_and(|scene| scene.being_written);
        let state = view.three_d.scene(index)?;
        let failed = (Some(Tone::Warning), Text::CustomAttemptTitle);
        let (tone, text) = match (state.work, state.hold) {
            _ if writing => (Some(Tone::Info), Text::CustomStateWriting),
            (Some(ThreeDWork::Waits), _) => (Some(Tone::Info), Text::ThreeDStateWaits),
            (Some(ThreeDWork::Draws { .. }), _) => (Some(Tone::Info), Text::ThreeDStateDrawing),
            (Some(ThreeDWork::Fetches), _) => (Some(Tone::Info), Text::ThreeDStateFetching),
            (Some(ThreeDWork::Looks), _) => (Some(Tone::Info), Text::ThreeDStateLooking),
            (None, Some(ThreeDHold::ToSetUp)) => (None, Text::ThreeDStateToSetUp),
            (None, Some(ThreeDHold::ToWrite)) if attempt => failed,
            (None, Some(ThreeDHold::ToWrite)) => (None, Text::CustomStateToWrite),
            (None, Some(ThreeDHold::Stopped)) => (Some(Tone::Warning), Text::CustomStateStopped),
            (None, Some(ThreeDHold::WordsChanged)) => (Some(Tone::Warning), Text::ThreeDStateWords),
            (None, Some(ThreeDHold::ToDraw)) => (None, Text::ThreeDStateToDraw),
            (None, Some(ThreeDHold::NotDrawn)) => (Some(Tone::Danger), Text::ThreeDStateNotDrawn),
            (None, Some(ThreeDHold::ToName)) => (Some(Tone::Info), Text::ThreeDStateToName),
            (None, None) => match state.state {
                ThreeDState::Review => (Some(Tone::Info), Text::SceneCardReview),
                ThreeDState::Stopped { .. } => (Some(Tone::Warning), Text::CustomStateStopped),
                _ if attempt => failed,
                ThreeDState::Ready { quick: true } => (Some(Tone::Info), Text::ThreeDStateQuick),
                _ => return None,
            },
        };
        let word = tr(self.bardo.read(cx), text);
        Some(match tone {
            Some(tone) => State::toned(tone, word),
            None => State::to_do(word),
        })
    }

    /// *Draw 3D scenes (n)*, for the stage's bar, with how long it takes.
    pub(super) fn three_d_tools(&self, leads: bool, cx: &Context<Self>) -> Option<Action> {
        let view = self.scenes.as_ref().filter(|view| !view.is_busy())?;
        let bardo = self.bardo.read(cx);
        let n = view.three_d.to_draw.len();
        if n == 0 {
            return None;
        }
        let held = (view.stale.then(|| self.held(cx)).flatten())
            // What it needs, and the way there, is on each scene.
            .or_else(|| (view.three_d.not_ready).map(|_| tr(bardo, Text::ThreeDNotReady)))
            .or_else(|| {
                self.waits_for(cx, |index, text| {
                    text == SceneText::ThreeD && view.three_d.to_draw.contains(&index)
                })
            });
        let time = view.three_d.time.map(|time| bardo.drawing_time_said(time));
        Some(
            Action::on(
                "draw-3d-scenes",
                bardo.text_with(Text::ThreeDDrawAll, &[("n", &n.to_string())]),
                kit::lead_if(leads && held.is_none(), kit::Lead::NextStep),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.three_d_action(window, cx, |bardo, id| bardo.draw_three_d_scenes(id));
                }),
            )
            .estimate(time.map(SharedString::from))
            .anchor(TourAnchor::Control(Control::ScenesDrawThreeD))
            .disabled(held),
        )
    }

    /// The jobs of 3D scenes: what runs, with *Stop*, and why one failed
    /// while a scene still waits for it.
    pub(super) fn three_d_jobs(&self, cx: &Context<Self>) -> Vec<Notice> {
        let Some(view) = self.scenes.as_ref() else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        let three = &view.three_d;
        let holds = three.holds();
        let working = (three.scenes.iter().enumerate()).find_map(|(index, scene)| {
            let work = scene.as_ref()?.work?;
            matches!(work, ThreeDWork::Draws { .. }).then(|| (index, work_said(bardo, work)))
        });
        let drawing = working.map(|(index, said)| {
            let scene = bardo.text_with(Text::UnsavedSceneName, &[("n", &(index + 1).to_string())]);
            format!("{}: {scene} · {said}", bardo.text(Text::ThreeDDrawingRuns))
        });
        [
            (
                "three-d-drawing",
                three.drawing.as_ref(),
                (Text::ThreeDDrawingRuns, Text::ThreeDDrawingStopped),
                drawing,
                // One with a clip may have been drawn again, and failed.
                holds.to_draw + holds.not_drawn > 0
                    || (three.scenes.iter().flatten()).any(|scene| scene.not_drawn.is_some()),
            ),
            (
                "three-d-setup",
                three.setup.as_ref(),
                (Text::ThreeDSetupRuns, Text::ThreeDSetupStopped),
                None,
                holds.to_set_up > 0,
            ),
            (
                "three-d-names",
                three.naming.as_ref(),
                (Text::ThreeDNamesRun, Text::ThreeDNamesStopped),
                None,
                holds.to_name > 0,
            ),
        ]
        .into_iter()
        .filter_map(|(id, job, texts, says, waits)| {
            self.three_d_job(id, job?, texts, says, waits, cx)
        })
        .collect()
    }

    fn three_d_job(
        &self,
        id: &'static str,
        job: &Job,
        (runs, over): (Text, Text),
        says: Option<String>,
        waits: bool,
        cx: &Context<Self>,
    ) -> Option<Notice> {
        let bardo = self.bardo.read(cx);
        if job.state().is_active() {
            let of = job.id();
            let says = says.unwrap_or_else(|| bardo.text(runs).into_owned());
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
        (job.state() == JobState::Failed)
            .then(|| Notice::failed(id, tr(bardo, over), Some(failure), bardo))
    }

    /// The Scenes stage of the inspector for a 3D scene: what leads (its
    /// clip, and what it waits for) and what follows the narration (what it
    /// is made of, its picture and its form).
    pub(super) fn three_d_sections(
        &self,
        index: usize,
        scene: &Scene,
        shows: Option<AnyElement>,
        locked: bool,
        cx: &Context<Self>,
    ) -> (Vec<InspectorSection>, Vec<InspectorSection>) {
        let bardo = self.bardo.read(cx);
        let code = (CodeKind::Script.record(scene)).filter(|_| CodeKind::Script.is_shown(scene));
        let writing = (self.scenes.as_ref())
            .and_then(|view| view.three_d.written.scene(index))
            .is_some_and(|scene| scene.being_written);
        // With a version to review the two stand side by side in its place,
        // and one that stopped with no script yet says all there is.
        let replaced = !writing
            && code.is_some_and(|code| {
                code.waiting().is_some() || (code.writing().is_some() && !code.has_page())
            });
        let mut lead = Vec::new();
        if !replaced {
            lead.push(self.three_d_media(index, scene, locked, cx));
        }
        let mut rest: Vec<InspectorSection> = (shows.into_iter())
            .map(|shows| InspectorSection::of([shows]).ruled())
            .collect();
        let (Some(kept), Some(state)) = (
            scene.three_d_scene(),
            (self.scenes.as_ref()).and_then(|view| view.three_d.scene(index)),
        ) else {
            if let Some(StoredThreeDScene::Newer { .. }) = scene.three_d() {
                let note = kit::said(Tone::Info, Text::ThreeDNewer, bardo, cx).text_caption();
                lead.push(InspectorSection::of([note.into_any_element()]));
            }
            return (lead, rest);
        };
        if let Some(code) = code {
            let script = (CodeKind::Script, index);
            lead.extend(self.code_decisions(script, scene, code, locked, cx));
        }
        // One version is chosen before anything is drawn again: what the
        // one in use waits for is said, and does not lead.
        if !writing && (!replaced || state.hold.is_some()) {
            lead.extend(self.three_d_decision(index, kept, (state, !replaced), locked, cx));
        }
        let notes = self.three_d_notes(kept, state, cx);
        if !notes.is_empty() {
            rest.push(InspectorSection::of(notes).ruled());
        }
        rest.extend(self.script_notes(kept, state, cx));
        let form = (self.three_d_form.as_ref()).filter(|form| form.index == index);
        if let Some(form) = form {
            rest.push(self.make_section(index, kept.make(), form, locked, cx));
            match kept.make() {
                Make::Map => rest.push(self.map_section(form, state, locked, cx)),
                Make::Model => {
                    rest.extend(self.model_sections(form, scene, kept, state, locked, cx))
                }
                Make::Written => {
                    let script = (CodeKind::Script, index);
                    let subject = self.subject_section(script, code, locked, cx);
                    if state.hold == Some(ThreeDHold::ToWrite) && !writing {
                        // What there is to do on it: before the narration.
                        lead.extend(subject.map(|section| InspectorSection {
                            ruled: false,
                            ..section
                        }));
                    } else {
                        rest.extend(subject);
                    }
                    let used = code.and_then(|code| code.in_use());
                    rest.extend(used.map(|used| self.page_section(script, used, cx)));
                }
            }
        }
        (lead, rest)
    }

    /// The clip by one of its frames, who drew it, and playing it.
    fn three_d_media(
        &self,
        index: usize,
        scene: &Scene,
        locked: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let mut media = InspectorSection::new(tr(bardo, Text::ThreeDTitle));
        // What a script left under a map or a model is said where that is.
        if let Some(said) = self.three_d_own_state(index, cx) {
            media = media.beside(kit::state(&said, cx));
        }
        let clip = self
            .project
            .and_then(|id| bardo.three_d_clip_path(id, scene));
        let anchor = TourAnchor::Control(Control::SceneThreeDClip);
        let script = (CodeKind::Script, index);
        let used = (CodeKind::Script.record(scene))
            .filter(|_| CodeKind::Script.is_shown(scene))
            .and_then(|code| code.in_use());
        let writing = (self.scenes.as_ref())
            .and_then(|view| view.three_d.written.scene(index))
            .is_some_and(|scene| scene.being_written);
        // Who wrote it, and having it written otherwise.
        let written = |media: InspectorSection| {
            let Some(used) = used else {
                return media;
            };
            let media = media.body(kit::field_note(made_by(bardo, used), cx));
            if writing {
                return media;
            }
            let change = self.change_button(script, ChangeOf::InUse, locked, cx);
            let first = change.is_some();
            media.body(
                kit::buttons()
                    .children(change.map(|change| kit::line_start_if(first, change)))
                    .child(kit::line_start_if(
                        !first,
                        self.rewrite_button(index, locked, cx),
                    )),
            )
        };
        let Some(clip) = clip else {
            if writing {
                media = media.body(self.writing_step(script, scene, cx));
            }
            let frames = (used.is_some())
                .then(|| self.script_frames(scene, ChangeOf::InUse, cx))
                .flatten();
            let media = match frames {
                Some(frames) => media
                    .body(frames)
                    .body(kit::field_note(tr(bardo, Text::ThreeDFramesHint), cx)),
                None if CodeKind::Script.is_shown(scene) => media,
                None => media.body(kit::field_note(tr(bardo, Text::ThreeDHint), cx)),
            };
            return written(media).anchor(anchor);
        };
        let frame = self.frame(false, cx);
        let picture = (self.standing_picture(scene, cx))
            .map(|path| framed(path, ObjectFit::Contain, frame.is_upright()).into_any_element());
        media = media.body(framed_picture(
            picture,
            tr(bardo, Text::ThreeDNoClip),
            frame,
            cx,
        ));
        if writing {
            media = media.body(self.writing_step(script, scene, cx));
        }
        let plate = scene.three_d_scene().and_then(ThreeDScene::plate);
        if let Some(plate) = plate {
            let device = match plate.device.as_str() {
                "CPU" => bardo.text(Text::BlenderDeviceProcessor).into_owned(),
                card => card.to_owned(),
            };
            let said = bardo.text_with(
                Text::ThreeDMadeBy,
                &[
                    ("version", &plate.blender),
                    ("device", &device),
                    ("samples", &plate.samples.to_string()),
                ],
            );
            media = media.body(kit::field_note(said, cx));
        }
        written(media)
            .action(
                kit::button(
                    ("three-d-play", index),
                    tr(bardo, Text::ComposedPlay),
                    kit::Rank::Quiet,
                )
                .on_click(move |_, _, cx| cx.open_with_system(&clip)),
            )
            .anchor(anchor)
    }

    /// What the scene waits for and the way out of it; for one that waits
    /// for nothing, drawing it again.
    fn three_d_decision(
        &self,
        index: usize,
        kept: &ThreeDScene,
        (state, leads): (&ThreeDSceneView, bool),
        locked: bool,
        cx: &Context<Self>,
    ) -> Option<InspectorSection> {
        let bardo = self.bardo.read(cx);
        if let Some(work) = state.work {
            let said = work_said(bardo, work);
            return Some(InspectorSection::of([h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(div().min_w_0().text_body().child(said))
                .into_any_element()]));
        }
        let keep = || {
            (kept.plate().is_some() && !kept.plays_another_script()).then(|| {
                kit::button(
                    ("three-d-keep", index),
                    tr(bardo, Text::CustomKeepClip),
                    kit::Rank::Secondary,
                )
                .disabled(locked)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.three_d_action(window, cx, |bardo, id| bardo.keep_three_d_clip(id, index));
                }))
            })
        };
        let section = InspectorSection::default();
        Some(match state.hold {
            Some(ThreeDHold::WordsChanged) => section
                .body(
                    kit::notice(
                        Tone::Warning,
                        tr(
                            bardo,
                            match kept.make() {
                                Make::Written => Text::ThreeDWordsWrittenHint,
                                Make::Map | Make::Model => Text::ThreeDWordsHint,
                            },
                        ),
                        cx,
                    )
                    .text_caption(),
                )
                .body(
                    kit::buttons().child(
                        kit::button(
                            ("three-d-words", index),
                            tr(bardo, Text::ThreeDUseWords),
                            kit::lead_if(leads, kit::Lead::Decision),
                        )
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.three_d_action(window, cx, |bardo, id| {
                                    bardo.use_three_d_words(id, index)
                                });
                            },
                        )),
                    ),
                ),
            Some(ThreeDHold::ToName) => section
                .body(kit::field_note(tr(bardo, Text::ThreeDNameHint), cx))
                .body(
                    kit::buttons().child(
                        kit::button(
                            ("three-d-names", index),
                            tr(bardo, Text::ThreeDNameAgain),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.three_d_action(window, cx, |bardo, id| {
                                    bardo.write_three_d_names(id)
                                });
                            },
                        )),
                    ),
                ),
            // What there is to fill in says what it lacks.
            Some(ThreeDHold::ToSetUp | ThreeDHold::ToWrite | ThreeDHold::Stopped) => return None,
            hold => {
                let mut section = section;
                if state.from_outside {
                    let note = tr(bardo, Text::ThreeDFromOutside);
                    section = section.body(kit::notice(Tone::Info, note, cx).text_caption());
                }
                match (hold, &state.not_drawn) {
                    (_, Some(failed)) => {
                        let why = match failed.why {
                            NotDrawnWhy::Scene => Text::ThreeDNotDrawnScene,
                            NotDrawnWhy::Blender => Text::ThreeDNotDrawnBlender,
                            NotDrawnWhy::Files => Text::ThreeDNotDrawnFiles,
                        };
                        section = section
                            .body(kit::said(Tone::Danger, why, bardo, cx).text_caption())
                            .body(h_flex().child(kit::details(
                                ("three-d-not-drawn", index),
                                tr(bardo, Text::Details),
                                vec![SharedString::from(failed.detail.clone())],
                            )));
                    }
                    (Some(_), _) => {
                        section =
                            section.body(kit::field_note(tr(bardo, Text::ThreeDToDrawHint), cx));
                    }
                    (None, _) if state.state == (ThreeDState::Ready { quick: true }) => {
                        section =
                            section.body(kit::field_note(tr(bardo, Text::ThreeDQuickHint), cx));
                    }
                    _ => {}
                }
                section = section.body(self.draw_controls(
                    index,
                    state,
                    (hold.is_some(), leads),
                    locked,
                    cx,
                ));
                if kept.is_written() && kept.goes_back() {
                    let back = kit::button(
                        ("three-d-go-back", index),
                        tr(bardo, Text::ThreeDGoBack),
                        kit::Rank::Secondary,
                    )
                    .disabled(locked)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.three_d_action(window, cx, |bardo, id| {
                                bardo.go_back_to_script(id, index)
                            });
                        },
                    ));
                    return Some(
                        section
                            .body(kit::buttons().child(back))
                            .body(kit::field_note(tr(bardo, Text::ThreeDGoBackHint), cx)),
                    );
                }
                let keep = hold.is_some().then(keep).flatten();
                if let Some(keep) = keep {
                    section = section
                        .body(kit::buttons().child(keep))
                        .body(kit::field_note(tr(bardo, Text::ThreeDKeepHint), cx));
                }
                section
            }
        })
    }

    /// *Draw it* and *Quick version*, with how long each takes; what they
    /// wait for, when nothing can be drawn.
    fn draw_controls(
        &self,
        index: usize,
        state: &ThreeDSceneView,
        (waits, leads): (bool, bool),
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let view = self.scenes.as_ref();
        if let Some(why) = view.and_then(|view| view.three_d.not_ready) {
            return kit::said(Tone::Info, not_ready_said(why), bardo, cx)
                .text_caption()
                .into_any_element();
        }
        let stale = view.is_some_and(|view| view.stale);
        let off = locked || stale || !state.can_draw;
        let leads = waits && leads && !off;
        let button = |id: &'static str, text: Text, rank: kit::Asked, finish: DrawFinish| {
            kit::button((id, index), tr(bardo, text), rank)
                .disabled(off)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.save_then(window, cx, |bardo, id| {
                        bardo.draw_three_d_scene(id, index, finish)
                    });
                }))
        };
        let full = match waits && !off {
            true => Text::ThreeDDraw,
            false if state.state == (ThreeDState::Ready { quick: true }) => Text::ThreeDDrawFull,
            false => Text::ThreeDDrawAgain,
        };
        let buttons = kit::buttons()
            .child(button(
                "three-d-draw",
                full,
                kit::lead_if(leads, kit::Lead::Decision),
                DrawFinish::Full,
            ))
            .child(button(
                "three-d-quick",
                Text::ThreeDDrawQuick,
                kit::Rank::Secondary.into(),
                DrawFinish::Quick,
            ));
        let time = state.full.zip(state.quick).map(|(full, quick)| {
            let said = bardo.text_with(
                Text::ThreeDDrawTime,
                &[
                    ("full", &bardo.drawing_time_said(full)),
                    ("quick", &bardo.drawing_time_said(quick)),
                ],
            );
            kit::field_note(said, cx)
        });
        let held = (stale.then(|| self.held(cx)).flatten()).map(|why| kit::field_note(why, cx));
        kit::anchor(
            TourAnchor::Control(Control::SceneThreeDDraw),
            v_flex()
                .gap_1()
                .child(buttons)
                .children(time)
                .children(held),
        )
        .into_any_element()
    }

    /// What the scene has to say of itself: numbers with no source, names
    /// in another language, relief drawn higher than it is.
    fn three_d_notes(
        &self,
        kept: &ThreeDScene,
        state: &ThreeDSceneView,
        cx: &App,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let mut notes = Vec::new();
        if kept.is_in_source_language() {
            notes.push(
                v_flex()
                    .gap_1()
                    .child(kit::chip(
                        Tone::Warning,
                        tr(bardo, Text::ThreeDSourceText),
                        cx,
                    ))
                    .child(kit::field_note(tr(bardo, Text::ThreeDSourceTextHint), cx))
                    .into_any_element(),
            );
        }
        if kept.make() == Make::Map {
            if let Some(subject) = kept.subject().filter(|_| kept.is_only_proposed()) {
                let said = bardo.text_with(Text::ThreeDSubject, &[("subject", subject)]);
                notes.push(kit::field_note(said, cx).into_any_element());
            }
            if let Some(map) = kept.map().filter(|map| map.height > 1) {
                let n = map.height.to_string();
                let said = bardo.text_with(Text::ThreeDMapHeightSaid, &[("n", &n)]);
                notes.push(
                    kit::notice(Tone::Info, said, cx)
                        .text_caption()
                        .into_any_element(),
                );
            }
        }
        // Said where the scene stands, but for one that something waits
        // beside.
        let beside = matches!(
            state.state,
            ThreeDState::Review | ThreeDState::Stopped { has_script: true }
        );
        if beside && kept.plate().is_some_and(|plate| plate.quick) && state.hold.is_none() {
            notes.push(kit::field_note(tr(bardo, Text::ThreeDQuickHint), cx).into_any_element());
        }
        // Each is said on its name once the form shows what is saved.
        let edited = (self.three_d_form.as_ref()).is_some_and(|form| form.changed(kept.make()));
        if edited && !state.flags.is_empty() {
            let flags = (state.flags.iter())
                .map(|(_, flag)| kit::field_error(tr(bardo, Text::ComposedFlagName(*flag)), cx));
            notes.push(v_flex().children(flags).into_any_element());
        }
        notes
    }

    /// *Check this scene*: what the free checks saw in the script in use.
    fn script_notes(
        &self,
        kept: &ThreeDScene,
        state: &ThreeDSceneView,
        cx: &App,
    ) -> Option<InspectorSection> {
        let bardo = self.bardo.read(cx);
        let used = kept.script().filter(|_| kept.is_written())?;
        let other_frame = state.other_frame.then(|| {
            kit::said(Tone::Info, Text::CustomOtherFrame, bardo, cx)
                .text_caption()
                .into_any_element()
        });
        let notes: Vec<_> = (findings_list(bardo, &used.findings, cx).into_iter())
            .chain(other_frame)
            .collect();
        if notes.is_empty() {
            return None;
        }
        let mut section = InspectorSection::new(tr(bardo, Text::CustomFindingsTitle));
        section.body = notes;
        Some(section.ruled())
    }

    fn make_section(
        &self,
        index: usize,
        make: Make,
        form: &ThreeDForm,
        locked: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let choices = kit::choices(
            format!("three-d-make-{index}"),
            Make::ALL.map(|make| {
                kit::Segment::from(tr(bardo, make_name(make)))
                    .disabled(locked || form.importing)
                    .anchor(match make {
                        Make::Map => TourAnchor::Control(Control::SceneThreeDMap),
                        Make::Model => TourAnchor::Control(Control::SceneThreeDModel),
                        Make::Written => TourAnchor::Control(Control::SceneThreeDWritten),
                    })
            }),
            Make::ALL.iter().position(|one| *one == make),
            cx.listener(move |this, picked: &usize, window, cx| {
                let Some(make) = Make::ALL.get(*picked).copied() else {
                    return;
                };
                this.edit_three_d(cx, |form| {
                    form.close_pickers();
                    form.tried = false;
                });
                this.three_d_action(window, cx, |bardo, id| bardo.turn_three_d(id, index, make));
            }),
            cx,
        );
        InspectorSection::new(tr(bardo, Text::ThreeDMake))
            .beside(guide::info(
                bardo,
                ("three-d-info", index),
                tr(bardo, Text::ThreeDHint),
                guide::refs::SCENES_THREE_D,
            ))
            .body(choices)
            .ruled()
    }

    /// A typed field with what is wrong with it. One for a place offers
    /// those of Bardo's list that it may be.
    fn typed_field(
        &self,
        form: &ThreeDForm,
        field: ThreeDField,
        (label, hint): (SharedString, Option<Text>),
        problems: &ThreeDProblems,
        locked: bool,
        cx: &Context<Self>,
    ) -> Option<FormField> {
        let bardo = self.bardo.read(cx);
        let language = (self.scenes.as_ref())?.three_d.language;
        let input = kit::input(form.inputs.get(&field)?).disabled(locked);
        let places = form.draft.offers(field);
        let mut row = FormField::new(label, input)
            .error(problems.field(field).map(|text| tr(bardo, text)))
            .hint(hint.map(|hint| FieldHint::always(tr(bardo, hint))));
        if !places.is_empty() && !locked {
            let names = places.iter().map(|place| {
                let (name, country) = (place.name(language), place.country(language));
                SharedString::from(match country {
                    "" => name.to_owned(),
                    country => format!("{name} · {country}"),
                })
            });
            row.after.push(
                kit::choices_in_columns(
                    format!("three-d-places-{}-{}", form.index, field_id(field)),
                    names.collect::<Vec<_>>(),
                    None,
                    1,
                    cx.listener(move |this, picked: &usize, _, cx| {
                        let Some(place) = places.get(*picked).copied() else {
                            return;
                        };
                        this.choose_place(field, place, language, cx);
                    }),
                    cx,
                )
                .into_any_element(),
            );
        }
        Some(row)
    }

    /// One of the places offered for `field` was pressed.
    pub(super) fn choose_place(
        &mut self,
        field: ThreeDField,
        place: &Place,
        language: UiLanguage,
        cx: &mut Context<Self>,
    ) {
        self.edit_three_d(cx, |form| {
            form.draft.choose(field, place, language);
            form.refill();
        });
    }

    /// The button that places `field` by a press on the picture.
    fn mark_button(
        &self,
        form: &ThreeDForm,
        field: ThreeDField,
        locked: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let model = matches!(field, ThreeDField::Label(_));
        let has_picture = match model {
            true => form.hits.is_some(),
            false => form.preview.image.is_some(),
        };
        let marking = form.marking == Some(field);
        let text = match model {
            true => Text::ThreeDMarkModel,
            false => Text::ThreeDMark,
        };
        has_picture.then(|| {
            kit::line_start(
                kit::button(
                    ("three-d-mark", form.index * 1_000 + field_id(field)),
                    tr(bardo, text),
                    kit::Rank::Quiet,
                )
                .selected(marking)
                .disabled(locked)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit_three_d(cx, |form| {
                        form.marking = (!marking).then_some(field);
                        form.missed = false;
                        form.show_picture.set(!marking);
                        // It starts at the middle, for who marks with no
                        // mouse.
                        if let (false, ThreeDField::Label(at)) = (marking, field) {
                            form.mark_label(at, 0.5, 0.5, false);
                        }
                    });
                })),
            )
            .into_any_element()
        })
    }

    /// The picture places are marked on, with a pin on each.
    fn marked_picture(
        &self,
        form: &ThreeDForm,
        picture: AnyElement,
        pins: Vec<(f64, f64, SharedString)>,
        aspect: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let drawn = form.drawn.clone();
        let size = kit::scaled(10.);
        let pins = (pins.into_iter())
            .filter(|(x, y, _)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y))
            .map(|(x, y, name)| {
                // A name on the right half stands to the left of its pin.
                let left = x > 0.5;
                let said = div()
                    .absolute()
                    .top(-kit::scaled(4.))
                    .map(|said| match left {
                        true => said.right(kit::scaled(14.)),
                        false => said.left(kit::scaled(14.)),
                    })
                    .px_1()
                    .rounded(t.radius)
                    .bg(t.surface)
                    .text_color(t.text)
                    .text_caption()
                    .whitespace_nowrap()
                    .child(name.clone());
                div()
                    .absolute()
                    .left(relative(x as f32))
                    .top(relative(y as f32))
                    .ml(-size / 2.)
                    .mt(-size / 2.)
                    .size(size)
                    .rounded_full()
                    .bg(t.accent)
                    .border_2()
                    .border_color(t.surface)
                    .when(!name.is_empty(), |pin| pin.child(said))
            });
        let marking = form.marking.map(|field| {
            let what = marked_name(bardo, form, field);
            let (tone, said) = match form.missed {
                true => (Tone::Warning, Text::ThreeDMarkMissed),
                false => (Tone::Info, Text::ThreeDMarking),
            };
            kit::notice(tone, bardo.text_with(said, &[("what", &what)]), cx).text_caption()
        });
        v_flex()
            .relative()
            .gap_1()
            // With what says to press on it.
            .child(kit::reveal_once(
                Rc::clone(&form.show_picture),
                Some(self.scene_scroller(cx)),
            ))
            .children(marking)
            .child(
                div()
                    .id("three-d-picture")
                    .debug_selector(|| "three-d-picture".into())
                    .relative()
                    // An upright one fits in a low window with what is said
                    // over it. As a `max_w` it would keep the full height.
                    .map(|picture| match aspect < 1. {
                        true => picture.w(kit::scaled(UPRIGHT_WIDTH)),
                        false => picture.w_full(),
                    })
                    .aspect_ratio(aspect)
                    .overflow_hidden()
                    .rounded(t.radius)
                    .bg(t.sunken)
                    .when(form.marking.is_some(), |picture| picture.cursor_crosshair())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, press: &MouseDownEvent, _, cx| {
                            this.mark_on_picture(press, cx);
                        }),
                    )
                    .child(picture)
                    .child(scene_chat::record_bounds(drawn))
                    .children(pins),
            )
            .into_any_element()
    }

    fn mark_on_picture(&mut self, press: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(form) = self.three_d_form.as_ref() else {
            return;
        };
        let (Some(field), Some(bounds)) = (form.marking, form.drawn.get()) else {
            return;
        };
        let x = f64::from((press.position.x - bounds.left()) / bounds.size.width);
        let y = f64::from((press.position.y - bounds.top()) / bounds.size.height);
        self.mark_at(field, x, y, cx);
    }

    /// Places `field` at `x` and `y` of the picture, as shares of its sides.
    pub(super) fn mark_at(&mut self, field: ThreeDField, x: f64, y: f64, cx: &mut Context<Self>) {
        self.edit_three_d(cx, |form| match field {
            ThreeDField::Label(at) => form.mark_label(at, x, y, true),
            field => {
                let map = form.draft.preview_map();
                if let Some(at) = map.and_then(|map| point_on_map(&map, x, y)) {
                    form.draft.mark(field, at);
                    form.marking = None;
                    form.refill();
                }
            }
        });
    }

    /// What an element waits for: a word of the narration, or `without`
    /// one, with picking it.
    fn three_d_cue(
        &self,
        form: &ThreeDForm,
        slot: ThreeDCue,
        (enters, without): (Text, Text),
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let Some(view) = self.scenes.as_ref() else {
            return div().into_any_element();
        };
        let index = form.index;
        let composed = &view.composed;
        let words = composed.words.get(index).map_or(&[][..], Vec::as_slice);
        let id = index * 1_000 + cue_id(slot);
        let cue = form.draft.cue(slot);
        let holds = cue.is_none_or(|cue| composed.holds(index, cue));
        let word = (cue.filter(|_| holds))
            .and_then(|cue| words.get(cue.at))
            .map_or_else(
                || tr(bardo, without),
                |word| SharedString::from(format!("“{word}”")),
            );
        let picking = form.picking == Some(slot);
        let mut row = v_flex().gap_1().child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(kit::field_note(tr(bardo, enters), cx))
                .child(div().text_body().child(word))
                .when(!words.is_empty(), |line| {
                    line.child(
                        kit::button(
                            ("three-d-pick-word", id),
                            tr(bardo, Text::ComposedPickWord),
                            kit::Rank::Quiet,
                        )
                        .selected(picking)
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.edit_three_d(cx, |form| {
                                    form.close_pickers();
                                    form.picking = (!picking).then_some(slot);
                                });
                            },
                        )),
                    )
                })
                .when(cue.is_some(), |line| {
                    line.child(
                        kit::button(
                            ("three-d-clear-word", id),
                            tr(bardo, Text::ComposedClearCue),
                            kit::Rank::Quiet,
                        )
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.edit_three_d(cx, |form| {
                                    form.draft.set_cue(slot, None);
                                    form.picking = None;
                                });
                            },
                        )),
                    )
                }),
        );
        if !holds {
            row = row.child(kit::field_error(tr(bardo, Text::ComposedPickAgain), cx));
        }
        if picking {
            let picked = cue.filter(|_| holds).map(|cue| cue.at);
            row = row.child(kit::choices(
                format!("three-d-word-{id}"),
                words.iter().enumerate().map(|(at, word)| {
                    kit::Segment::from(word.clone()).disabled(
                        locked
                            || !form.draft.may_wait(slot, at)
                            || composed.cue_on(index, at).is_none(),
                    )
                }),
                picked,
                cx.listener(move |this, at: &usize, _, cx| {
                    let cue =
                        (this.scenes.as_ref()).and_then(|view| view.composed.cue_on(index, *at));
                    this.edit_three_d(cx, |form| {
                        form.draft.set_cue(slot, cue);
                        form.picking = None;
                    });
                }),
                cx,
            ));
        }
        row.into_any_element()
    }

    /// Where a number comes from in the dossier, and what the value check
    /// says of it.
    fn three_d_value(
        &self,
        form: &ThreeDForm,
        value: ThreeDValue,
        locked: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let view = self.scenes.as_ref()?;
        let composed = &view.composed;
        let entry = form.draft.entry(value);
        if !form.draft.shows_a_number(value) {
            return None;
        }
        let (place, make) = match value {
            ThreeDValue::Name(at) => (Some(at), Make::Map),
            ThreeDValue::Water => (None, Make::Map),
            ThreeDValue::Label(at) => (Some(at), Make::Model),
        };
        let flags = (view.three_d.scene(form.index).into_iter())
            .filter(|_| !form.changed(make))
            .flat_map(|state| &state.flags)
            .filter(|(of, _)| *of == place)
            .map(|(_, flag)| kit::field_error(tr(bardo, Text::ComposedFlagName(*flag)), cx));
        let mut row = v_flex().gap_1().children(flags);
        if composed.entries.is_empty() && entry.is_none() {
            return Some(row.into_any_element());
        }
        let id = form.index * 1_000 + place.unwrap_or(99);
        let named = (entry.and_then(|entry| composed.entry(entry))).map_or_else(
            || tr(bardo, Text::ComposedNoSource),
            |entry| SharedString::from(entry_name(entry)),
        );
        let choosing = form.choosing == Some(value);
        row = row.child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(kit::field_note(tr(bardo, Text::ComposedSource), cx))
                .child(div().min_w_0().text_body().child(named))
                .child(
                    kit::button(
                        ("three-d-pick-entry", id),
                        tr(bardo, Text::ComposedPickSource),
                        kit::Rank::Quiet,
                    )
                    .selected(choosing)
                    .disabled(locked)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.edit_three_d(cx, |form| {
                                form.close_pickers();
                                form.choosing = (!choosing).then_some(value);
                            });
                        },
                    )),
                ),
        );
        if choosing {
            let entries: Vec<_> = std::iter::once(None)
                .chain(composed.entries.iter().map(|entry| Some(entry.id)))
                .collect();
            let names = std::iter::once(tr(bardo, Text::ComposedNoSource)).chain(
                (composed.entries.iter()).map(|entry| SharedString::from(entry_name(entry))),
            );
            row = row.child(kit::choices_in_columns(
                format!("three-d-entry-{id}"),
                names,
                entries.iter().position(|one| *one == entry),
                1,
                cx.listener(move |this, picked: &usize, _, cx| {
                    if let Some(chosen) = entries.get(*picked).copied() {
                        this.edit_three_d(cx, |form| {
                            form.draft.set_entry(value, chosen);
                            form.choosing = None;
                        });
                    }
                }),
                cx,
            ));
        }
        Some(row.into_any_element())
    }

    /// A relief map: the map from above with its places, its ground and its
    /// form.
    fn map_section(
        &self,
        form: &ThreeDForm,
        state: &ThreeDSceneView,
        locked: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let draft = &form.draft;
        let problems = lacks_of(draft, draft.to_map().err().unwrap_or_default(), form.tried);
        let map = draft.preview_map();
        let fetching = state.work == Some(ThreeDWork::Fetches);
        let needs_ground = map.is_some() && form.preview.of.is_none();

        let mut groups = Vec::new();
        let typed = |field, label: Text, hint| {
            self.typed_field(form, field, (tr(bardo, label), hint), &problems, locked, cx)
        };
        // Where it is, and the ground there.
        let mut place = FormGroup::new(tr(bardo, Text::ThreeDMapPlace))
            .fields(typed(
                ThreeDField::Centre,
                Text::ThreeDMapCentre,
                Some(Text::ThreeDMapCentreHint),
            ))
            .fields(typed(
                ThreeDField::Width,
                Text::ThreeDMapWidth,
                Some(Text::ThreeDMapWidthHint),
            ));
        if let Some(image) = form.preview.image.clone() {
            let picture = img(image)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element();
            let pins = map.as_ref().map(pins_of).unwrap_or_default();
            place = place.body(self.marked_picture(form, picture, pins, 1., cx));
        } else if form.preview.failed {
            place = place.body(kit::said(
                Tone::Warning,
                Text::ThreeDMapPreviewFailed,
                bardo,
                cx,
            ));
        } else {
            let waits = match (&map, form.preview.drawing) {
                (_, true) => Text::ThreeDMapDrawing,
                (Some(_), false) => Text::ThreeDMapNeedsGround,
                (None, _) => Text::ThreeDMapNeedsPlace,
            };
            // With its center said, what lacks is the width, and that field
            // says so.
            if map.is_some() || draft.at(ThreeDField::Centre).is_none() {
                place = place.body(kit::field_note(tr(bardo, waits), cx));
            }
        }
        if needs_ground || form.preview.failed {
            let leads = needs_ground && !fetching && !locked;
            let fetch = kit::button(
                ("three-d-fetch", index),
                tr(bardo, Text::ThreeDFetchGround),
                kit::lead_if(leads, kit::Lead::Decision),
            )
            .disabled(locked || fetching)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.save_then(window, cx, |bardo, id| bardo.fetch_ground(id, index));
            }));
            place = place.body(kit::anchor(
                TourAnchor::Control(Control::SceneThreeDGround),
                v_flex()
                    .gap_1()
                    .child(kit::buttons().child(fetch))
                    .child(kit::field_note(tr(bardo, Text::ThreeDFetchHint), cx))
                    .when(form.changed(Make::Map), |under| {
                        under.child(kit::field_note(tr(bardo, Text::ThreeDFetchSaves), cx))
                    }),
            ));
        }
        groups.push(place);

        // How it is drawn.
        let heights: Vec<u8> = (MAP_LIMITS.height.0..=MAP_LIMITS.height.1).collect();
        let at = heights.iter().position(|n| *n == draft.map.height());
        let names: Vec<SharedString> = (heights.iter())
            .map(|n| match n {
                1 => tr(bardo, Text::ThreeDMapHeightReal),
                n => bardo
                    .text_with(Text::ThreeDMapHeightTimes, &[("n", &n.to_string())])
                    .into(),
            })
            .collect();
        let height = kit::choice_select(
            format!("three-d-height-{index}"),
            names,
            at,
            locked,
            cx.listener(move |this, picked: &usize, _, cx| {
                let height = heights.get(*picked).copied();
                this.edit_three_d(cx, |form| form.draft.map.height = height);
            }),
        );
        let colours = kit::choices(
            format!("three-d-colours-{index}"),
            MapColours::ALL.map(|colours| {
                let text = match colours {
                    MapColours::Natural => Text::ThreeDMapColoursNatural,
                    MapColours::Channel => Text::ThreeDMapColoursChannel,
                };
                kit::Segment::from(tr(bardo, text)).disabled(locked)
            }),
            MapColours::ALL
                .iter()
                .position(|one| *one == draft.map.colours),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(colours) = MapColours::ALL.get(*picked).copied() {
                    this.edit_three_d(cx, |form| form.draft.map.colours = colours);
                }
            }),
            cx,
        );
        let camera = kit::choice_select(
            format!("three-d-camera-{index}"),
            MapCamera::ALL.map(|camera| {
                let text = match camera {
                    MapCamera::FlyIn => Text::ThreeDMapCameraFly,
                    MapCamera::Orbit => Text::ThreeDMapCameraOrbit,
                    MapCamera::FollowRoute => Text::ThreeDMapCameraRoute,
                    MapCamera::Across => Text::ThreeDMapCameraAcross,
                };
                kit::Segment::from(tr(bardo, text))
                    .disabled(camera == MapCamera::FollowRoute && draft.map.route.is_none())
            }),
            MapCamera::ALL
                .iter()
                .position(|one| *one == draft.map.camera),
            locked,
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(camera) = MapCamera::ALL.get(*picked).copied() {
                    this.edit_three_d(cx, |form| form.draft.map.camera = camera);
                }
            }),
        );
        groups.push(
            FormGroup::unnamed()
                .field(FormField::new(tr(bardo, Text::ThreeDMapHeight), height))
                .field(FormField::new(tr(bardo, Text::ThreeDMapColours), colours))
                .field(FormField::new(tr(bardo, Text::ThreeDMapCamera), camera)),
        );

        let names = FormGroup::new(tr(bardo, Text::ThreeDMapNames))
            .note(FieldHint::always(tr(bardo, Text::ThreeDMapNamesHint)));
        groups.push(names);
        for at in 0..draft.map.names.len() {
            let fields = [
                typed(ThreeDField::Name(at), Text::ThreeDNameText, None),
                typed(ThreeDField::NameAt(at), Text::ThreeDNameAt, None).map(|mut field| {
                    let mark = self.mark_button(form, ThreeDField::NameAt(at), locked, cx);
                    field.after.extend(mark);
                    field
                        .after
                        .extend(unseen_said(bardo, form, ThreeDField::NameAt(at), cx));
                    field
                }),
            ];
            groups.push(self.name_group(
                form,
                (Make::Map, at),
                fields.into_iter().flatten().collect(),
                locked,
                cx,
            ));
        }
        // Under the last name, or what says what they are.
        if let Some(last) = groups.last_mut() {
            last.body.extend(self.add_name(form, Make::Map, locked, cx));
        }
        groups.push(self.route_group(form, &problems, locked, cx));
        groups.push(self.water_group(form, &problems, locked, cx));
        let body = self.three_d_form_body(form, Make::Map, groups, &problems, locked, cx);
        InspectorSection::new(tr(bardo, Text::ThreeDMakeMap))
            .body(body)
            .ruled()
    }

    /// One name: what it says, where it points, its word and its source.
    fn name_group(
        &self,
        form: &ThreeDForm,
        (make, at): (Make, usize),
        fields: Vec<FormField>,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let (cue, value) = match make {
            Make::Map => (ThreeDCue::Name(at), ThreeDValue::Name(at)),
            // A written scene has no names of its own to list.
            Make::Model | Make::Written => (ThreeDCue::Label(at), ThreeDValue::Label(at)),
        };
        let name = bardo.text_with(Text::ThreeDNameN, &[("n", &(at + 1).to_string())]);
        let remove = kit::button(
            ("three-d-remove-name", form.index * 100 + at),
            tr(bardo, Text::ThreeDRemoveName),
            kit::Rank::Quiet,
        )
        .disabled(locked)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.edit_three_d(cx, |form| {
                form.draft.remove_name(make, at);
                form.close_pickers();
                form.refill();
            });
        }));
        let mut group = FormGroup::new(name)
            .beside(remove)
            .fields(fields)
            .body(self.three_d_cue(
                form,
                cue,
                (Text::ThreeDEnters, Text::ThreeDWithTheScene),
                locked,
                cx,
            ));
        if let Some(value) = self.three_d_value(form, value, locked, cx) {
            group = group.body(value);
        }
        group
    }

    fn add_name(
        &self,
        form: &ThreeDForm,
        make: Make,
        locked: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        form.draft.can_add_name(make).then(|| {
            let add = kit::button(
                ("three-d-add-name", form.index),
                tr(bardo, Text::ThreeDAddName),
                kit::Rank::Secondary,
            )
            .disabled(locked)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.edit_three_d(cx, |form| form.draft.add_name(make));
            }));
            h_flex().child(add).into_any_element()
        })
    }

    fn route_group(
        &self,
        form: &ThreeDForm,
        problems: &ThreeDProblems,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let route = form.draft.map.route.as_ref();
        let mut group =
            FormGroup::new(tr(bardo, Text::ThreeDMapRoute)).field(FormField::unlabeled(
                kit::checkbox(
                    ("three-d-route", index),
                    tr(bardo, Text::ThreeDMapRouteOn),
                    route.is_some(),
                )
                .disabled(locked)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_three_d(cx, |form| {
                        form.draft.set_route(on);
                        form.close_pickers();
                        form.refill();
                    });
                })),
            ));
        let Some(route) = route else {
            return group;
        };
        for at in 0..route.stops.len() {
            let n = (at + 1).to_string();
            let label = bardo.text_with(Text::ThreeDMapStop, &[("n", &n)]).into();
            let field = ThreeDField::Stop(at);
            let Some(mut field_row) =
                self.typed_field(form, field, (label, None), problems, locked, cx)
            else {
                continue;
            };
            let remove = form.draft.can_remove_stop().then(|| {
                kit::button(
                    ("three-d-remove-stop", index * 100 + at),
                    bardo.text_with(Text::ThreeDRemoveStop, &[("n", &n)]),
                    kit::Rank::Quiet,
                )
                .disabled(locked)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit_three_d(cx, |form| {
                        form.draft.remove_stop(at);
                        form.close_pickers();
                        form.refill();
                    });
                }))
            });
            field_row.after.push(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(self.mark_button(form, field, locked, cx))
                    .children(remove)
                    .into_any_element(),
            );
            field_row.after.extend(unseen_said(bardo, form, field, cx));
            group = group.field(field_row);
        }
        if form.draft.can_add_stop() {
            group = group.body(
                h_flex().child(
                    kit::button(
                        ("three-d-add-stop", index),
                        tr(bardo, Text::ThreeDMapAddStop),
                        kit::Rank::Secondary,
                    )
                    .disabled(locked)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.edit_three_d(cx, |form| form.draft.add_stop());
                    })),
                ),
            );
        }
        group
            .body(self.three_d_cue(
                form,
                ThreeDCue::RouteFrom,
                (Text::ThreeDStartsOn, Text::ThreeDWithTheScene),
                locked,
                cx,
            ))
            .body(self.three_d_cue(
                form,
                ThreeDCue::RouteTo,
                (Text::ThreeDEndsOn, Text::ThreeDAtTheEnd),
                locked,
                cx,
            ))
    }

    fn water_group(
        &self,
        form: &ThreeDForm,
        problems: &ThreeDProblems,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let water = form.draft.map.water.as_ref();
        let group = FormGroup::new(tr(bardo, Text::ThreeDMapWater))
            .note(FieldHint::always(tr(bardo, Text::ThreeDMapWaterHint)))
            .field(FormField::unlabeled(
                kit::checkbox(
                    ("three-d-water", index),
                    tr(bardo, Text::ThreeDMapWaterOn),
                    water.is_some(),
                )
                .disabled(locked)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_three_d(cx, |form| {
                        form.draft.set_water(on);
                        form.close_pickers();
                        form.refill();
                    });
                })),
            ));
        let Some(water) = water else {
            return group;
        };
        let metres = self.typed_field(
            form,
            ThreeDField::Metres,
            (tr(bardo, Text::ThreeDMapMetres), None),
            problems,
            locked,
            cx,
        );
        let mut group = group
            .fields(metres)
            .field(FormField::unlabeled(
                kit::checkbox(
                    ("three-d-metres-shown", index),
                    tr(bardo, Text::ThreeDMapMetresShown),
                    water.shown,
                )
                .disabled(locked)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_three_d(cx, |form| {
                        if let Some(water) = &mut form.draft.map.water {
                            water.shown = on;
                        }
                    });
                })),
            ))
            .body(self.three_d_cue(
                form,
                ThreeDCue::WaterFrom,
                (Text::ThreeDStartsOn, Text::ThreeDWithTheScene),
                locked,
                cx,
            ))
            .body(self.three_d_cue(
                form,
                ThreeDCue::WaterTo,
                (Text::ThreeDEndsOn, Text::ThreeDAtTheEnd),
                locked,
                cx,
            ));
        if let Some(value) = self.three_d_value(form, ThreeDValue::Water, locked, cx) {
            group = group.body(value);
        }
        group
    }

    /// A 3D model: its file, how Blender sees it, and its form.
    fn model_sections(
        &self,
        form: &ThreeDForm,
        scene: &Scene,
        kept: &ThreeDScene,
        state: &ThreeDSceneView,
        locked: bool,
        cx: &Context<Self>,
    ) -> Vec<InspectorSection> {
        let mut sections = vec![self.model_file(form, kept, locked, cx)];
        let Some((shot, draft)) = kept.model().zip(form.draft.model.as_ref()) else {
            return sections;
        };
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let problems = form.draft.to_model(shot).err().unwrap_or_default();
        let problems = lacks_of(&form.draft, problems, form.tried);
        let mut groups = Vec::new();

        // How it looks, where names are marked.
        let path = self.project.and_then(|id| bardo.model_look_path(id, scene));
        let looking = state.work == Some(ThreeDWork::Looks);
        let stale = (shot.look.as_ref()).is_none_or(|look| look.of != shot.looks());
        let mut looks = FormGroup::new(tr(bardo, Text::ThreeDModelLook));
        match path {
            Some(path) => {
                let upright = self.frame(false, cx).is_upright();
                let picture = img(path)
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element();
                let pins = (draft.names.iter())
                    .filter_map(|name| {
                        let (_, grid) = form.hits.as_ref()?;
                        let (x, y) = grid.place_of(name.at?)?;
                        Some((x, y, SharedString::from(name.text.trim().to_owned())))
                    })
                    .collect();
                let aspect = if upright { 9. / 16. } else { 16. / 9. };
                looks = looks.body(self.marked_picture(form, picture, pins, aspect, cx));
            }
            None => {
                looks = looks.body(kit::field_note(tr(bardo, Text::ThreeDModelNotLooked), cx));
            }
        }
        if stale || looking {
            let not_ready = (self.scenes.as_ref()).and_then(|view| view.three_d.not_ready);
            looks = looks.body(match not_ready {
                Some(why) => kit::said(Tone::Info, not_ready_said(why), bardo, cx)
                    .text_caption()
                    .into_any_element(),
                None => kit::buttons()
                    .child(
                        kit::button(
                            ("three-d-look", index),
                            tr(bardo, Text::ThreeDModelLookAgain),
                            kit::lead_if(
                                shot.look.is_none() && !looking && !locked,
                                kit::Lead::Decision,
                            ),
                        )
                        .disabled(locked || looking)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.save_then(window, cx, |bardo, id| {
                                    bardo.look_at_model(id, index)
                                });
                            },
                        )),
                    )
                    .into_any_element(),
            });
        }
        groups.push(looks);

        let action = kit::choices(
            format!("three-d-action-{index}"),
            ModelAction::ALL.map(|action| {
                let text = match action {
                    ModelAction::Turn => Text::ThreeDModelTurn,
                    ModelAction::Approach => Text::ThreeDModelApproach,
                };
                kit::Segment::from(tr(bardo, text)).disabled(locked)
            }),
            (ModelAction::ALL.iter()).position(|one| *one == draft.action),
            cx.listener(|this, picked: &usize, _, cx| {
                let action = ModelAction::ALL.get(*picked).copied();
                this.edit_three_d(cx, |form| {
                    if let Some((model, action)) = form.draft.model.as_mut().zip(action) {
                        model.action = action;
                    }
                });
            }),
            cx,
        );
        let light = kit::choice_select(
            format!("three-d-light-{index}"),
            ModelLight::ALL.map(|light| {
                tr(
                    bardo,
                    match light {
                        ModelLight::Studio => Text::ThreeDModelLightStudio,
                        ModelLight::Side => Text::ThreeDModelLightSide,
                        ModelLight::Dark => Text::ThreeDModelLightDark,
                        ModelLight::Daylight => Text::ThreeDModelLightDaylight,
                    },
                )
            }),
            (ModelLight::ALL.iter()).position(|one| *one == draft.light),
            locked,
            cx.listener(|this, picked: &usize, _, cx| {
                let light = ModelLight::ALL.get(*picked).copied();
                this.edit_three_d(cx, |form| {
                    if let Some((model, light)) = form.draft.model.as_mut().zip(light) {
                        model.light = light;
                    }
                });
            }),
        );
        let ground = kit::checkbox(
            ("three-d-stands", index),
            tr(bardo, Text::ThreeDModelGround),
            draft.ground,
        )
        .disabled(locked)
        .on_click(cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.edit_three_d(cx, |form| {
                if let Some(model) = &mut form.draft.model {
                    model.ground = on;
                }
            });
        }));
        groups.push(
            FormGroup::unnamed()
                .field(
                    FormField::new(tr(bardo, Text::ThreeDModelAction), action)
                        .hint(Some(FieldHint::always(tr(bardo, Text::ThreeDModelStill)))),
                )
                .fields(self.typed_field(
                    form,
                    ThreeDField::Angle,
                    (tr(bardo, Text::ThreeDModelAngle), None),
                    &problems,
                    locked,
                    cx,
                ))
                .field(FormField::new(tr(bardo, Text::ThreeDModelLight), light))
                .field(FormField::unlabeled(ground)),
        );
        let names = FormGroup::new(tr(bardo, Text::ThreeDMapNames))
            .note(FieldHint::always(tr(bardo, Text::ThreeDModelNamesHint)));
        groups.push(names);
        for at in 0..draft.names.len() {
            let field = ThreeDField::Label(at);
            let label = (tr(bardo, Text::ThreeDNameText), None);
            let row =
                (self.typed_field(form, field, label, &problems, locked, cx)).map(|mut row| {
                    row.after.extend(self.mark_button(form, field, locked, cx));
                    row
                });
            groups.push(self.name_group(
                form,
                (Make::Model, at),
                row.into_iter().collect(),
                locked,
                cx,
            ));
        }
        // Under the last name, or what says what they are.
        if let Some(last) = groups.last_mut() {
            last.body
                .extend(self.add_name(form, Make::Model, locked, cx));
        }
        let body = self.three_d_form_body(form, Make::Model, groups, &problems, locked, cx);
        sections.push(
            InspectorSection::new(tr(bardo, Text::ThreeDMakeModel))
                .body(body)
                .ruled(),
        );
        sections
    }

    /// The 3D model's file: what it is and what was found in it, or what is
    /// declared of one about to come in.
    fn model_file(
        &self,
        form: &ThreeDForm,
        kept: &ThreeDScene,
        locked: bool,
        cx: &Context<Self>,
    ) -> InspectorSection {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let mut section = InspectorSection::new(tr(bardo, Text::ThreeDModelFile)).ruled();
        if let Some(shot) = kept.model() {
            let file = &shot.file;
            let basis = bardo.text(Text::DeclaredBasisName(file.declaration.basis().kind()));
            let mut facts = vec![bardo.text_with(Text::ThreeDModelBasis, &[("basis", &basis)])];
            if let Some(look) = &shot.look {
                let n = bardo.compact_count(look.facts.triangles);
                facts.push(bardo.text_with(Text::ThreeDModelTriangles, &[("n", &n)]));
                facts.push(size_said(bardo, &look.facts));
            }
            section = section
                .body(
                    div()
                        .min_w_0()
                        .text_body()
                        .child(SharedString::from(file.name.clone())),
                )
                .body(kit::field_note(facts.join(" · "), cx));
            if let Some(look) = &shot.look {
                if look.facts.is_heavy() {
                    section = section.body(
                        kit::notice(Tone::Warning, tr(bardo, Text::ThreeDModelHeavy), cx)
                            .text_caption(),
                    );
                }
                if look.facts.has_an_odd_size() {
                    let size = size_said(bardo, &look.facts);
                    let said = bardo.text_with(Text::ThreeDModelOddSize, &[("size", &size)]);
                    section = section.body(kit::notice(Tone::Info, said, cx).text_caption());
                }
            }
        }
        if let Some(file) = &form.draft.file {
            return section.body(self.declare_model(form, file, locked, cx));
        }
        let (text, rank) = match kept.model() {
            Some(_) => (Text::ThreeDModelAnother, kit::Rank::Secondary.into()),
            None => (
                Text::ThreeDModelChoose,
                kit::lead_if(!locked, kit::Lead::Decision),
            ),
        };
        let choose = kit::button(("three-d-choose-model", index), tr(bardo, text), rank)
            .disabled(locked)
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.choose_model(window, cx)),
            );
        section
            .body(kit::buttons().child(choose))
            .body(kit::field_note(tr(bardo, Text::ThreeDModelChooseHint), cx))
    }

    fn declare_model(
        &self,
        form: &ThreeDForm,
        file: &ModelFileDraft,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let busy = form.importing;
        let bases: Vec<_> = ModelFileDraft::bases().collect();
        let basis = file.basis();
        let offered = bases.clone();
        let choices = kit::choices(
            format!("three-d-basis-{index}"),
            bases
                .iter()
                .map(|basis| tr(bardo, Text::DeclaredBasisName(*basis))),
            bases.iter().position(|one| *one == basis),
            cx.listener(move |this, picked: &usize, _, cx| {
                let basis = offered.get(*picked).copied();
                this.edit_three_d(cx, |form| {
                    if let Some((file, basis)) = form.draft.file.as_mut().zip(basis) {
                        basis.code().clone_into(&mut file.basis);
                    }
                });
            }),
            cx,
        );
        let none = ThreeDProblems::default();
        let field = |field, label: Text| {
            self.typed_field(form, field, (tr(bardo, label), None), &none, busy, cx)
        };
        let detail = basis.detail().and_then(|detail| {
            field(
                ThreeDField::FileDetail,
                match detail {
                    BasisDetail::Address => Text::DeclaredDetailAddress,
                    BasisDetail::GrantedBy => Text::DeclaredDetailGrantedBy,
                    BasisDetail::What => Text::DeclaredDetailWhat,
                    BasisDetail::Work => Text::DeclaredDetailWork,
                },
            )
        });
        // The name as it is: a heading may be in capitals.
        let group = FormGroup::new(tr(bardo, Text::ThreeDModelImportTitle))
            .note(FieldHint::always(SharedString::from(file.name())))
            .field(
                FormField::new(tr(bardo, Text::DeclaredBasis), choices).hint(Some(
                    FieldHint::always(tr(bardo, Text::DeclaredBasisHint(basis))),
                )),
            )
            .fields(detail)
            .fields(field(ThreeDField::FileCredit, Text::DeclaredCredit))
            .fields(field(ThreeDField::FileNotice, Text::DeclaredNotice))
            .field(FormField::unlabeled(
                kit::checkbox(
                    ("three-d-declared", index),
                    tr(bardo, Text::DeclaredConfirm),
                    form.confirmed,
                )
                .disabled(busy)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_three_d(cx, |form| form.confirmed = on);
                })),
            ));
        let save = kit::buttons()
            .child(
                kit::button(
                    ("three-d-import", index),
                    tr(bardo, Text::DeclaredSave),
                    kit::lead_if(!busy && !locked, kit::Lead::Decision),
                )
                .disabled(busy || locked)
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.import_model(window, cx)),
                ),
            )
            .child(
                kit::button(
                    ("three-d-import-cancel", index),
                    tr(bardo, Text::DeclaredCancel),
                    kit::Rank::Quiet,
                )
                .disabled(busy)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.edit_three_d(cx, |form| {
                        form.draft.file = None;
                        form.import_error = None;
                    });
                })),
            )
            .when(busy, |row| {
                row.child(Spinner::new().small())
                    .child(kit::field_note(tr(bardo, Text::DeclaredImporting), cx))
            });
        let error = form
            .import_error
            .map(|why| kit::said(Tone::Danger, why, bardo, cx).into_any_element());
        v_flex()
            .gap_2()
            .child(kit::form_group(group, 0, 1, None, cx))
            .child(kit::save_bar(Vec::new(), save, None, error))
            .into_any_element()
    }

    /// The groups of a form, and *Save*.
    fn three_d_form_body(
        &self,
        form: &ThreeDForm,
        make: Make,
        groups: Vec<FormGroup>,
        problems: &ThreeDProblems,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        // Saving names as they are settles those of another language.
        let marked = (self.scene_of(form.plan, index))
            .and_then(Scene::three_d_scene)
            .is_some_and(ThreeDScene::is_in_source_language);
        let changed = form.changed(make);
        let can_save = changed || marked;
        // The ground that is missing leads the way to the first drawing.
        let leads = can_save && (make == Make::Model || form.preview.of.is_some());
        let save = kit::buttons()
            .child(
                kit::button(
                    ("three-d-save", index),
                    tr(bardo, Text::ThreeDSave),
                    kit::lead_if(leads && !locked, kit::Lead::Decision),
                )
                .disabled(locked || !can_save)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.save_three_d(window, cx);
                })),
            )
            .when(changed, |row| {
                row.child(
                    kit::button(
                        ("three-d-cancel", index),
                        tr(bardo, Text::ComposedCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.cancel_three_d(make, cx);
                        },
                    )),
                )
                .child(self.unsaved_chip("three-d-unsaved", cx))
            });
        // What is wrong may be a screen above.
        let blocked = (problems.form)
            .or_else(|| problems.fields.first().map(|(_, problem)| *problem))
            .map(|problem| kit::field_refusal(problem, bardo, cx).into_any_element());
        v_flex()
            .min_w_0()
            .gap_3()
            .children(
                (groups.into_iter().enumerate())
                    .map(|(n, group)| kit::form_group(group, n, 1, None, cx)),
            )
            .child(
                div()
                    .relative()
                    .child(kit::save_bar(Vec::new(), save, None, blocked))
                    .child(kit::reveal_once(
                        Rc::clone(&form.show_refusal),
                        Some(self.scene_scroller(cx)),
                    )),
            )
            .into_any_element()
    }
}

impl ThreeDForm {
    /// Name `at` of the 3D model points at what the picture shows at `x` and
    /// `y`. One with a place keeps it unless `moves`.
    fn mark_label(&mut self, at: usize, x: f64, y: f64, moves: bool) {
        let hit = self.hits.as_ref().and_then(|(_, grid)| grid.at(x, y));
        let name = (self.draft.model.as_mut()).and_then(|model| model.names.get_mut(at));
        if let Some((hit, name)) = hit.zip(name)
            && (moves || name.at.is_none())
        {
            name.at = Some(hit);
            if moves {
                self.marking = None;
            }
        }
        self.missed = moves && hit.is_none();
    }
}

pub(super) fn not_ready_said(why: NotReady) -> Text {
    match why {
        NotReady::Test => Text::ThreeDNeedsTest,
        NotReady::Card(_) => Text::ThreeDCardFailed,
    }
}

/// What a job does with a scene now.
fn work_said(bardo: &Bardo, work: ThreeDWork) -> String {
    match work {
        ThreeDWork::Waits => bardo.text(Text::ThreeDWaitsToDraw).into_owned(),
        ThreeDWork::Fetches => bardo.text(Text::ThreeDFetching).into_owned(),
        ThreeDWork::Looks => bardo.text(Text::ThreeDLooking).into_owned(),
        ThreeDWork::Draws { at: 0, .. } => bardo.text(Text::ThreeDBuilding).into_owned(),
        ThreeDWork::Draws { at, of, left } => {
            let (at, of) = (at.to_string(), of.to_string());
            match left {
                Some(left) => bardo.text_with(
                    Text::ThreeDFrameLeft,
                    &[
                        ("at", &at),
                        ("of", &of),
                        ("time", &bardo.drawing_time_said(left)),
                    ],
                ),
                None => bardo.text_with(Text::ThreeDFrame, &[("at", &at), ("of", &of)]),
            }
        }
    }
}

/// That the video does not show the place in `field` when it is due, where
/// that is so.
fn unseen_said(
    bardo: &Bardo,
    form: &ThreeDForm,
    field: ThreeDField,
    cx: &App,
) -> Option<AnyElement> {
    let at = form.draft.at(field)?;
    let unseen = match field {
        ThreeDField::NameAt(_) => &form.preview.unseen.names,
        _ => &form.preview.unseen.route,
    };
    unseen.contains(&at).then(|| {
        kit::said(Tone::Warning, Text::ThreeDPlaceUnseen, bardo, cx)
            .text_caption()
            .into_any_element()
    })
}

/// The places of `map`, with what each is called.
fn pins_of(map: &ReliefMap) -> Vec<(f64, f64, SharedString)> {
    let names = (map.names.iter()).map(|name| (name.at, SharedString::from(name.text.clone())));
    let stops = (map.route.iter().flat_map(|route| &route.points).enumerate())
        .map(|(at, point)| (*point, SharedString::from((at + 1).to_string())));
    (stops.chain(names))
        .map(|(at, name)| {
            let (x, y) = place_on_map(map, at);
            (x, y, name)
        })
        .collect()
}

/// What is being placed: what the name says, or which one it is.
fn marked_name(bardo: &Bardo, form: &ThreeDForm, field: ThreeDField) -> String {
    let (said, text, at) = match field {
        ThreeDField::NameAt(at) => (
            form.draft.text(ThreeDField::Name(at)),
            Text::ThreeDNameN,
            at,
        ),
        ThreeDField::Stop(at) => ("", Text::ThreeDMapStop, at),
        ThreeDField::Label(at) => (form.draft.text(field), Text::ThreeDNameN, at),
        _ => return String::new(),
    };
    match said.trim() {
        "" => bardo.text_with(text, &[("n", &(at + 1).to_string())]),
        said => said.to_owned(),
    }
}

/// A distinct number for each field, for its controls' ids.
fn field_id(field: ThreeDField) -> usize {
    match field {
        ThreeDField::Centre => 0,
        ThreeDField::Width => 1,
        ThreeDField::Metres => 2,
        ThreeDField::Angle => 3,
        ThreeDField::FileDetail => 4,
        ThreeDField::FileCredit => 5,
        ThreeDField::FileNotice => 6,
        ThreeDField::Name(at) => 100 + at,
        ThreeDField::NameAt(at) => 200 + at,
        ThreeDField::Stop(at) => 300 + at,
        ThreeDField::Label(at) => 400 + at,
    }
}

fn cue_id(slot: ThreeDCue) -> usize {
    match slot {
        ThreeDCue::Name(at) => at,
        ThreeDCue::Label(at) => 20 + at,
        ThreeDCue::RouteFrom => 50,
        ThreeDCue::RouteTo => 51,
        ThreeDCue::WaterFrom => 52,
        ThreeDCue::WaterTo => 53,
    }
}
