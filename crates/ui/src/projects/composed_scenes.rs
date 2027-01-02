//! Composed scenes by hand on the Scenes stage (#473): a scene's form,
//! one design at a time, with each element's cue picked on the scene's
//! words and each value's entry in the dossier; the settled frame drawn
//! as the form changes; and what the stage, Clips and the editor say of
//! such a scene.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::kit::TextRoles as _;
use bardo_app::bardo_domain::{
    Composition, Design, Scene, ScenePlanId, SceneText, StoredComposition, TypedText, UnsavedText,
};
use bardo_app::{
    ComposedDraft, ComposedScenesView, Control, CueSlot, DraftErrors, DraftField, EntrySlot,
    FieldProblem, FormProblem, KeptDraft, PreviewFrame, ScenesView, Stage, Text, TourAnchor,
    scene_states,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Selectable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, ObjectFit, RenderImage, SharedString, Subscription,
    Window, div, img,
};

use super::ProjectsScreen;
use super::character_form::CharacterPart;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup, InspectorSection};
use crate::shell::tr;

/// The longest side of the form's preview, in pixels: small enough to
/// draw as the form changes, large enough for the inspector.
const PREVIEW_SIDE: u32 = 480;

/// The form of the composed scene the inspector shows (#473).
pub(super) struct ComposedForm {
    /// The scene it belongs to.
    pub index: usize,
    plan: ScenePlanId,
    /// The composition it was opened from (the scene's, as stored); `None`
    /// for a scene that has none yet, which turns composed on *Save*.
    opened: Option<Composition>,
    pub draft: ComposedDraft,
    pub(super) inputs: HashMap<DraftField, Entity<InputState>>,
    subscriptions: HashMap<DraftField, Subscription>,
    /// The element whose word is being picked.
    pub picking: Option<CueSlot>,
    /// What has the keyboard once a pick closes: the button it came from,
    /// or what comes next. Without it Tab starts the window over.
    next: Option<NextButton>,
    next_focus: Rc<Cell<bool>>,
    /// The value whose dossier entry is being picked.
    pub choosing: Option<EntrySlot>,
    /// *Save* was pressed with something wrong: every error shows.
    pub tried: bool,
    /// *Save* was just refused: what it says scrolls into view, since the
    /// errors that open above push it down.
    show_refusal: Rc<Cell<bool>>,
    preview: Preview,
    /// What only a posed character's part of the form keeps (#826).
    pub character: CharacterPart,
}

/// A button of the form that the keyboard goes to when what was pressed
/// leaves with its pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NextButton {
    PickWord(CueSlot),
    ChangePose(usize),
    AddPose,
}

/// The settled frame the form shows.
#[derive(Default)]
struct Preview {
    /// What it shows, or is being drawn for, with what the scene's clip was
    /// made from: a pose kept or graphics changed elsewhere compose the clip
    /// again and leave the composition as it is.
    of: Option<(Composition, Option<String>)>,
    image: Option<Arc<RenderImage>>,
    drawing: bool,
    failed: bool,
    /// The character's poses, by their place in the form, that the scene
    /// has no time to show.
    pub left_out: Vec<usize>,
}

impl ComposedForm {
    fn new(
        index: usize,
        plan: ScenePlanId,
        opened: Option<Composition>,
        decimal_comma: bool,
    ) -> Self {
        let draft = opened
            .as_ref()
            .map_or_else(|| ComposedDraft::new(Design::Title), ComposedDraft::of)
            .with_decimal(if decimal_comma { ',' } else { '.' });
        Self {
            index,
            plan,
            opened,
            draft,
            inputs: HashMap::new(),
            subscriptions: HashMap::new(),
            picking: None,
            next: None,
            next_focus: Rc::default(),
            choosing: None,
            tried: false,
            show_refusal: Rc::default(),
            preview: Preview::default(),
            character: CharacterPart::default(),
        }
    }

    /// A press with the mouse leaves the keyboard where it is: no ring
    /// shows for it.
    pub(super) fn lead_to(&mut self, next: NextButton, window: &Window) {
        if window.last_input_was_keyboard() {
            self.next = Some(next);
            self.next_focus.set(true);
        }
    }

    /// What `button` takes the keyboard by, when it is the one to.
    pub(super) fn led_to(&self, button: NextButton) -> Option<&Rc<Cell<bool>>> {
        (self.next == Some(button)).then_some(&self.next_focus)
    }

    /// Whether *Save* would keep anything other than what the scene
    /// keeps: compared as compositions, so a text left from another
    /// design, or a number typed with the language's mark, is no change.
    pub fn changed(&self) -> bool {
        match &self.opened {
            Some(opened) => self.draft.to_composition().ok().as_ref() != Some(opened),
            None => true,
        }
    }

    /// The name it is kept under while it is not saved.
    pub fn field(&self) -> TypedText {
        TypedText::Scene(self.plan, self.index, SceneText::Composed)
    }

    /// What it holds that is not saved. A new form nothing was done in has
    /// nothing to keep.
    pub fn unsaved(&self) -> Option<UnsavedText> {
        self.unsaved_as(false)
    }

    /// As `unsaved`, for a form that closes with `put_aside` because its
    /// scene shows something else.
    fn unsaved_as(&self, put_aside: bool) -> Option<UnsavedText> {
        let edited = match self.is_new() {
            true => {
                let blank = ComposedDraft::new(Design::Title).with_decimal(self.draft.decimal);
                self.draft != blank
            }
            false => {
                (self.opened.as_ref()).is_some_and(|opened| self.draft.holds_more_than(opened))
            }
        };
        edited.then(|| UnsavedText {
            text: KeptDraft {
                draft: self.draft.clone(),
                put_aside,
            }
            .to_text(),
            over: (self.opened.as_ref())
                .map(Composition::to_json)
                .unwrap_or_default(),
        })
    }

    /// The poses the preview had no time to show, by their place in the
    /// form.
    pub fn poses_left_out(&self) -> &[usize] {
        &self.preview.left_out
    }

    /// Whether it is a new one, for a scene not composed yet.
    pub fn is_new(&self) -> bool {
        self.opened.is_none()
    }
}

/// A composition as the scene keeps it, when this Bardo can read it.
fn readable(scene: &Scene) -> Option<&Composition> {
    scene.composition().and_then(StoredComposition::composition)
}

/// A form's filled fields, a line for each: what it is and what it says.
fn said_in_lines<'a>(
    bardo: &bardo_app::Bardo,
    design: Design,
    fields: impl IntoIterator<Item = (DraftField, &'a str)>,
) -> String {
    let lines = (fields.into_iter())
        .map(|(field, text)| format!("{}: {text}", bardo.text(field_text(design, field))));
    lines.collect::<Vec<_>>().join("\n")
}

/// `frame` as the window draws it: the window's images hold BGRA.
pub(crate) fn render_image(frame: PreviewFrame) -> Option<Arc<RenderImage>> {
    let mut bgra = frame.rgba;
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(frame.width, frame.height, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// The label of a text field of the form.
fn field_text(design: Design, field: DraftField) -> Text {
    match field {
        DraftField::Title => Text::ComposedFieldTitle,
        DraftField::Subtitle => Text::ComposedFieldSubtitle,
        DraftField::Footnote => Text::ComposedFieldFootnote,
        DraftField::Value | DraftField::ItemValue(_) => Text::ComposedFieldValue,
        DraftField::Prefix => Text::ComposedFieldPrefix,
        DraftField::Unit => Text::ComposedFieldUnit,
        DraftField::Caption => Text::ComposedFieldCaption,
        DraftField::Quotation => Text::ComposedFieldQuotation,
        DraftField::By => Text::ComposedFieldBy,
        DraftField::Role => Text::ComposedFieldRole,
        DraftField::ItemLabel(_) => Text::ComposedFieldLabel,
        DraftField::ItemWhen(_) => Text::ComposedFieldWhen,
        DraftField::ItemText(_) if design == Design::Timeline => Text::ComposedFieldEvent,
        DraftField::ItemText(_) => Text::ComposedFieldLine,
    }
}

/// The short line under a field that says what to type, where one helps.
fn field_hint(design: Design, field: DraftField) -> Option<Text> {
    match field {
        DraftField::Footnote => Some(Text::ComposedFieldFootnoteHint),
        DraftField::Value => Some(Text::ComposedFieldValueHint),
        // One unit for every bar.
        DraftField::Unit if design == Design::Comparison => Some(Text::ComposedFieldUnitHint),
        _ => None,
    }
}

/// The item a field belongs to, if any.
fn field_item(field: DraftField) -> Option<usize> {
    match field {
        DraftField::ItemLabel(index)
        | DraftField::ItemValue(index)
        | DraftField::ItemText(index)
        | DraftField::ItemWhen(index) => Some(index),
        _ => None,
    }
}

/// What a field's problem says.
fn problem_text(bardo: &bardo_app::Bardo, problem: FieldProblem) -> SharedString {
    SharedString::from(match problem {
        FieldProblem::Required => bardo.text(Text::ComposedProblemRequired).into_owned(),
        FieldProblem::TooLong(n) => {
            bardo.text_with(Text::ComposedProblemTooLong, &[("n", &n.to_string())])
        }
        FieldProblem::NotDrawable(c) => {
            bardo.text_with(Text::ComposedProblemNotDrawable, &[("c", &c.to_string())])
        }
        FieldProblem::NotOneLine => bardo.text(Text::ComposedProblemNotOneLine).into_owned(),
        FieldProblem::NotANumber => bardo.text(Text::ComposedProblemNotANumber).into_owned(),
    })
}

/// What the whole form's problem says.
fn form_problem_text(bardo: &bardo_app::Bardo, problem: &FormProblem) -> SharedString {
    SharedString::from(match problem {
        FormProblem::Items { min, max } => bardo.text_with(
            Text::ComposedProblemItems,
            &[("min", &min.to_string()), ("max", &max.to_string())],
        ),
        FormProblem::CuesGoBack => bardo.text(Text::ComposedProblemCues).into_owned(),
        FormProblem::TooLarge => bardo.text(Text::ComposedProblemTooLarge).into_owned(),
        FormProblem::NoCharacter => bardo.text(Text::SceneCharacterNoCharacter).into_owned(),
    })
}

impl ProjectsScreen {
    /// Keeps the form on the composed scene the inspector shows: opened
    /// from the scene's composition, opened again when that changed under
    /// an unchanged form (a save, a version's marks), put away with what it
    /// holds when another scene is shown (#957). Its inputs follow its fields, and its preview is
    /// drawn again, off the window's thread, when what it would show
    /// changed.
    pub(super) fn prepare_composed_form(
        &mut self,
        stage: Stage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Another stage leaves the form as it is, for when Scenes is back.
        if stage != Stage::Scenes {
            return;
        }
        let shown = self.scenes.as_ref().and_then(|view| {
            let plan = view.plan.as_ref()?;
            let states = scene_states(view, stage);
            let index = self.shown_scene_index(&states)?;
            let scene = plan.scenes().get(index)?;
            Some((
                index,
                plan.id,
                scene.is_composed_scene(),
                readable(scene).cloned(),
                view.composed.decimal_comma,
            ))
        });
        let Some((index, plan, composed, stored, comma)) = shown else {
            self.put_composed_form_away(cx);
            return;
        };
        let keep = self.composed_form.as_ref().is_some_and(|form| {
            form.index == index
                && form.plan == plan
                // A new form stays while the scene is not composed; a
                // form of a composed scene, while it shows its
                // composition or holds changes of its own.
                && if composed {
                    form.opened == stored
                        || (form.unsaved().is_some()
                            && !form.is_new()
                            && (stored.as_ref())
                                .is_none_or(|stored| form.draft.holds_more_than(stored)))
                } else {
                    form.is_new()
                }
        });
        if !keep {
            self.put_composed_form_away(cx);
            self.composed_form = (self.takes_kept_form(plan, index))
                .then(|| self.kept_form(plan, index, comma))
                .flatten()
                .or_else(|| {
                    let stored = stored.filter(|_| composed)?;
                    Some(ComposedForm::new(index, plan, Some(stored), comma))
                });
            if self.composed_form.is_some() {
                self.unsaved.touched();
            }
        }
        if self.composed_form.is_none() {
            return;
        }
        self.sync_composed_inputs(window, cx);
        self.draw_pose_stills(cx);
        self.draw_composed_preview(cx);
    }

    /// What is kept of the form of scene `index`, and the composition it was
    /// opened from.
    fn kept_draft(
        &self,
        plan: ScenePlanId,
        index: usize,
    ) -> Option<(KeptDraft, Option<Composition>)> {
        let field = TypedText::Scene(plan, index, SceneText::Composed);
        let kept = self.unsaved.kept(field)?;
        let over = Composition::read(&kept.over).ok();
        Some((KeptDraft::read(&kept.text)?, over))
    }

    pub(super) fn scene_of(&self, plan: ScenePlanId, index: usize) -> Option<&Scene> {
        let now = self.scenes.as_ref()?.plan.as_ref()?;
        (now.id == plan).then(|| now.scene(index).ok())?
    }

    /// Whether what is kept of the form of scene `index` goes in it when the
    /// scene is shown: the scene is composed, or it is not and another kind
    /// was not picked for it since.
    pub(super) fn takes_kept_form(&self, plan: ScenePlanId, index: usize) -> bool {
        let kept = self.kept_draft(plan, index);
        let Some(((kept, over), scene)) = kept.zip(self.scene_of(plan, index)) else {
            return false;
        };
        match scene.is_composed_scene() {
            true => readable(scene).is_some(),
            false => over.is_none() && !kept.put_aside,
        }
    }

    /// The form of scene `index` as it was left; `None` when it holds
    /// nothing the scene does not keep.
    fn kept_form(&self, plan: ScenePlanId, index: usize, comma: bool) -> Option<ComposedForm> {
        let (kept, over) = self.kept_draft(plan, index)?;
        let stored = (self.scene_of(plan, index))
            .filter(|scene| scene.is_composed_scene())
            .and_then(readable);
        let opened = stored.map(|stored| over.unwrap_or_else(|| stored.clone()));
        let mut form = ComposedForm::new(index, plan, opened, comma);
        let decimal = form.draft.decimal;
        form.draft = kept.draft;
        // The video's language may have changed since.
        form.draft = form.draft.typed_with(decimal);
        let more = stored.is_none_or(|stored| form.draft.holds_more_than(stored));
        more.then_some(form)
    }

    /// The form leaves the screen: what it holds and was not saved is kept,
    /// and is in it again when its scene is back.
    pub(super) fn put_composed_form_away(&mut self, cx: &mut Context<Self>) {
        if self.composed_form.is_some() {
            self.keep_unsaved(cx);
            self.drop_composed_form(cx);
        }
    }

    /// Drops a form left on scenes that were planned again, with what it
    /// holds kept.
    pub(super) fn leave_replanned_form(
        &mut self,
        now: Option<ScenePlanId>,
        cx: &mut Context<Self>,
    ) {
        if (self.composed_form.as_ref()).is_some_and(|form| Some(form.plan) != now) {
            self.put_composed_form_away(cx);
        }
    }

    /// What the texts of a form kept say, a line for each.
    pub(super) fn form_texts(&self, unsaved: &UnsavedText, cx: &gpui_kit::App) -> String {
        let Some(kept) = KeptDraft::read(&unsaved.text) else {
            return String::new();
        };
        let (draft, bardo) = (kept.draft, self.bardo.read(cx));
        let mut lines = vec![said_in_lines(bardo, draft.design, draft.filled())];
        let blank = ComposedDraft::new(draft.design);
        for (design, field, text) in draft.filled_elsewhere(&blank) {
            lines.push(said_in_lines(bardo, design, [(field, text.as_str())]));
        }
        lines.retain(|line| !line.is_empty());
        lines.join("\n")
    }

    /// When the composition of the form's scene is no longer the one its
    /// edits were made on: the texts that are new in it, a line for each.
    pub(super) fn changed_under_the_form(&self, cx: &gpui_kit::App) -> Option<String> {
        let form = self.composed_form.as_ref()?;
        let opened = form.opened.as_ref()?;
        let now = readable(self.scene_of(form.plan, form.index)?)?;
        if now == opened {
            return None;
        }
        let was = ComposedDraft::of(opened);
        let now = ComposedDraft::of(now).with_decimal(form.draft.decimal);
        let was = was.with_decimal(form.draft.decimal);
        let new = (now.filled().into_iter())
            .filter(|(field, text)| was.design != now.design || was.text(*field).trim() != *text);
        Some(said_in_lines(self.bardo.read(cx), now.design, new))
    }

    /// Whether a new form is on scene `index`, not composed yet, on screen
    /// or put away.
    pub(super) fn composing(&self, index: usize) -> bool {
        self.composed_form_open(index)
            || (self.scenes.as_ref())
                .and_then(|view| view.plan.as_ref())
                .is_some_and(|plan| {
                    (plan.scene(index)).is_ok_and(|scene| !scene.is_composed_scene())
                        && self.takes_kept_form(plan.id, index)
                })
    }

    /// Whether a new form is open on scene `index`, not composed yet.
    pub(super) fn composed_form_open(&self, index: usize) -> bool {
        self.composed_form
            .as_ref()
            .is_some_and(|form| form.index == index && form.is_new())
    }

    /// A new form on scene `index`, on screen or put away with it, waits for
    /// *Composed* to be picked again: what the scene is now shows.
    pub(super) fn put_new_form_aside(
        &mut self,
        plan: ScenePlanId,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        self.close_new_composed_form(index, cx);
        if !self.composing(index) {
            return;
        }
        let field = TypedText::Scene(plan, index, SceneText::Composed);
        let kept = self.unsaved.kept(field).cloned();
        if let Some((mut unsaved, (mut kept, _))) = kept.zip(self.kept_draft(plan, index)) {
            kept.put_aside = true;
            unsaved.text = kept.to_text();
            self.keep_text(field, Some(unsaved));
        }
    }

    /// Closes a new form on scene `index`: another kind was picked. What was
    /// typed in it waits for *Composed* to be picked again.
    pub(super) fn close_new_composed_form(&mut self, index: usize, cx: &mut Context<Self>) {
        let form = (self.composed_form.as_ref()).filter(|_| self.composed_form_open(index));
        if let Some((field, unsaved)) = form.map(|form| (form.field(), form.unsaved_as(true))) {
            if unsaved.is_some() || !self.is_unreadable(field) {
                self.keep_text(field, unsaved);
            }
            self.drop_composed_form(cx);
        }
    }

    /// *Composed* among what a scene shows, or among an ad scene's kinds:
    /// it turns the scene composed again when it keeps a composition, and
    /// otherwise opens a new form, which turns it composed once saved.
    pub(super) fn composed_choice(
        &self,
        index: usize,
        scene: &Scene,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> super::found_scenes::Offer {
        let bardo = self.bardo.read(cx);
        let selected = !self.shows_custom(index, scene)
            && (scene.kind() == bardo_app::bardo_domain::SceneKind::Composed
                || self.composed_form_open(index));
        let keeps = scene.composition().is_some();
        super::found_scenes::Offer {
            segment: kit::Segment::from(tr(
                bardo,
                Text::SceneKindName(bardo_app::bardo_domain::SceneKind::Composed),
            ))
            .disabled(locked)
            .anchor(TourAnchor::Control(Control::SceneComposed)),
            chosen: selected,
            on_pick: Box::new(move |this, window, cx| {
                this.put_new_custom_aside(index, cx);
                if keeps {
                    this.scene_action(window, cx, |bardo, id| bardo.turn_composed(id, index));
                } else {
                    this.open_new_composed_form(index, cx);
                }
            }),
        }
    }

    /// Opens a new form on scene `index`, which turns composed once saved.
    pub(super) fn open_new_composed_form(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(plan) = self
            .scenes
            .as_ref()
            .and_then(|view| view.plan.as_ref())
            .map(|plan| plan.id)
        else {
            return;
        };
        // A new form already open on it keeps what it holds.
        if self.composed_form_open(index) {
            return;
        }
        let comma = self
            .scenes
            .as_ref()
            .is_some_and(|view| view.composed.decimal_comma);
        self.put_composed_form_away(cx);
        self.composed_form = (self.kept_form(plan, index, comma))
            .or_else(|| Some(ComposedForm::new(index, plan, None, comma)));
        self.unsaved.touched();
        cx.notify();
    }

    /// Closes the form, freeing its preview from the window's atlas.
    pub(super) fn drop_composed_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.composed_form.take() else {
            return;
        };
        for image in form
            .preview
            .image
            .into_iter()
            .chain(form.character.images())
        {
            cx.drop_image(image, None);
        }
    }

    /// One input for each text field of the form, holding the draft's text.
    fn sync_composed_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.composed_form.as_mut() else {
            return;
        };
        let fields: Vec<DraftField> = form.draft.fields().into_iter().map(|f| f.0).collect();
        form.inputs.retain(|field, _| fields.contains(field));
        form.subscriptions.retain(|field, _| fields.contains(field));
        for field in fields {
            if form.inputs.contains_key(&field) {
                continue;
            }
            let text = form.draft.text(field).to_owned();
            let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
            let subscription = cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, _, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }
                    let text = input.read(cx).value().to_string();
                    if let Some(form) = this.composed_form.as_mut() {
                        form.draft.set_text(field, text);
                    }
                    this.unsaved.touched();
                    cx.notify();
                },
            );
            form.inputs.insert(field, input);
            form.subscriptions.insert(field, subscription);
        }
    }

    /// Sets every input back to the draft's text: after the draft was
    /// replaced (*Cancel*) or its items moved (*Remove*).
    fn reset_composed_inputs(&mut self) {
        if let Some(form) = self.composed_form.as_mut() {
            form.inputs.clear();
            form.subscriptions.clear();
        }
    }

    /// Draws the preview of what the form holds, when it reads as a
    /// composition the preview does not show yet.
    fn draw_composed_preview(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project else {
            return;
        };
        let Some(form) = self.composed_form.as_mut() else {
            return;
        };
        let Some(composition) = form.draft.preview_composition() else {
            return;
        };
        let index = form.index;
        let clip = (self.scenes.as_ref())
            .and_then(|view| view.plan.as_ref()?.scenes().get(index)?.composed_clip())
            .map(|clip| clip.fingerprint.clone());
        let of = (composition, clip);
        if form.preview.of.as_ref() == Some(&of) {
            return;
        }
        let preview = match self
            .bardo
            .read(cx)
            .composed_preview(project, index, of.0.clone())
        {
            Ok(preview) => preview,
            Err(_) => {
                form.preview.of = Some(of);
                form.preview.drawing = false;
                form.preview.failed = true;
                return;
            }
        };
        let places = form.draft.preview_poses();
        form.preview.left_out = (preview.poses_left_out().into_iter())
            .filter_map(|index| places.get(index).copied())
            .collect();
        form.preview.of = Some(of.clone());
        form.preview.drawing = true;
        form.preview.failed = false;
        cx.spawn(async move |this, cx| {
            let frame = cx
                .background_executor()
                .spawn(async move { preview.draw(PREVIEW_SIDE) })
                .await;
            this.update(cx, |this, cx| {
                let Some(form) = this.composed_form.as_mut() else {
                    return;
                };
                // A newer drawing was asked for meanwhile.
                if form.index != index || form.preview.of.as_ref() != Some(&of) {
                    return;
                }
                form.preview.drawing = false;
                match frame.ok().and_then(render_image) {
                    Some(image) => {
                        // The last frame leaves the window's atlas.
                        if let Some(old) = form.preview.image.replace(image) {
                            cx.drop_image(old, None);
                        }
                        form.preview.failed = false;
                    }
                    None => form.preview.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// *Save*: keeps what the form holds as the scene's composition, which
    /// turns it composed; a form that reads as no composition shows why.
    fn save_composed_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.composed_form.as_mut() else {
            return;
        };
        let index = form.index;
        let composition = match form.draft.to_composition() {
            Ok(composition) => composition,
            Err(_) => {
                form.tried = true;
                form.show_refusal.set(true);
                cx.notify();
                return;
            }
        };
        let saved = self.scene_action(window, cx, |bardo, id| {
            bardo.save_composition(id, index, composition.clone())
        });
        if saved.is_some()
            && let Some(form) = self.composed_form.as_mut()
        {
            // The form shows what was kept, as the scene reads it.
            form.draft = ComposedDraft::of(&composition).with_decimal(form.draft.decimal);
            form.opened = Some(composition);
            form.tried = false;
            form.picking = None;
            form.choosing = None;
            self.reset_composed_inputs();
            self.keep_unsaved(cx);
        }
    }

    /// *Cancel*: a new form closes; one of a composed scene goes back to
    /// what the scene keeps.
    fn cancel_composed_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.composed_form.as_mut() else {
            return;
        };
        match form.opened.clone() {
            Some(opened) => {
                form.draft = ComposedDraft::of(&opened).with_decimal(form.draft.decimal);
                form.tried = false;
                form.picking = None;
                form.choosing = None;
                self.reset_composed_inputs();
            }
            None => {
                let field = form.field();
                self.drop_composed_form(cx);
                if !self.is_unreadable(field) {
                    self.settle_text(field);
                }
            }
        }
        self.keep_unsaved(cx);
        cx.notify();
    }

    pub(super) fn edit_composed_form(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut ComposedForm),
    ) {
        if let Some(form) = self.composed_form.as_mut() {
            // A button that never showed must not take the keyboard later.
            form.next = None;
            edit(form);
        }
        self.unsaved.touched();
        cx.notify();
    }

    /// The Scenes stage of the inspector for a composed scene, or one whose
    /// new form is open: what leads (the preview, its state and *Play*)
    /// and what follows the narration (what it shows, the version's marks
    /// and the form).
    pub(super) fn composed_form_sections(
        &self,
        index: usize,
        scene: &Scene,
        shows: Option<AnyElement>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<InspectorSection>, Vec<InspectorSection>) {
        let Some(view) = self.scenes.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let bardo = self.bardo.read(cx);
        let form = self
            .composed_form
            .as_ref()
            .filter(|form| form.index == index);
        let composed = scene.is_composed_scene();
        let failure = scene.failure().filter(|_| composed).map(|kind| {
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
        // The settled frame: the form's while it holds a composition, else
        // why there is none yet.
        let frame = self.frame(false, cx);
        // The last frame drawn while the form reads as a composition (the
        // next one is on its way); none while it does not.
        let shown = form
            .filter(|form| form.draft.preview_composition().is_some())
            .and_then(|form| form.preview.image.clone());
        let preview_note = match form {
            Some(form) if form.preview.drawing && shown.is_none() => {
                Some(Text::ComposedPreviewDrawing)
            }
            Some(form) if form.preview.failed => Some(Text::ComposedPreviewFailed),
            Some(form) if form.draft.preview_composition().is_none() && shown.is_none() => {
                Some(match form.draft.design {
                    Design::Character if form.draft.character.sheet.is_none() => {
                        Text::SceneCharacterPreviewWaits
                    }
                    _ => Text::ComposedPreviewWaits,
                })
            }
            _ => None,
        };
        let picture = super::scenes::framed_picture(
            shown.map(|image| {
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            }),
            preview_note.map_or_else(SharedString::default, |note| tr(bardo, note)),
            frame,
            cx,
        );
        let mut media = InspectorSection::new(tr(bardo, Text::ComposedPreview)).body(picture);
        if composed {
            let waits = view.to_compose.contains(&index);
            let clip = bardo
                .composed_clip_path(view.project.id, scene)
                .filter(|_| !waits);
            let missing = (view.missing_pictures.iter())
                .find(|(at, _)| *at == index)
                .map(|(_, missing)| *missing);
            media = media.body(match missing {
                Some(missing) => super::character_form::missing_note(bardo, missing, waits, cx),
                None if waits => super::muted(cx, tr(bardo, Text::ComposedToCompose)),
                None if (scene.composition())
                    .and_then(|stored| stored.composition())
                    .is_some_and(|it| it.character().is_some()) =>
                {
                    super::muted(cx, tr(bardo, Text::SceneCharacterMade))
                }
                None => super::muted(cx, tr(bardo, Text::ComposedNeverAnimated)),
            });
            if let Some(path) = clip {
                media = media.action(
                    kit::button(
                        ("composed-play", index),
                        tr(bardo, Text::ComposedPlay),
                        kit::Rank::Quiet,
                    )
                    .on_click(move |_, _, cx| cx.open_with_system(&path)),
                );
            }
        }
        let lead = failure.into_iter().chain(Some(media)).collect();
        // What the scene shows, then what a version left to check, then
        // the form itself.
        let mut notes: Vec<AnyElement> = Vec::new();
        // An on-screen value in an ad can be a claim, which the claims
        // check does not read.
        let shows_value = form
            .and_then(|form| form.draft.to_composition().ok())
            .or_else(|| readable(scene).cloned())
            .is_some_and(|composition| !composition.values().is_empty())
            // What a character says beside itself can be a claim too.
            || form.is_some_and(|form| form.draft.design == Design::Character);
        if view.project.is_ad() && shows_value {
            notes.push(
                kit::notice(Tone::Info, tr(bardo, Text::ComposedClaimsNote), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        let marks = scene.composed_marks();
        for (shown, title, hint) in [
            (
                marks.source_text,
                Text::ComposedSourceText,
                Text::ComposedSourceTextHint,
            ),
            (
                marks.cues_moved,
                Text::ComposedCheckCues,
                Text::ComposedCheckCuesHint,
            ),
        ] {
            if shown && composed {
                notes.push(
                    v_flex()
                        .gap_1()
                        .child(kit::chip(Tone::Warning, tr(bardo, title), cx))
                        .child(kit::note_said(hint, bardo, cx))
                        .into_any_element(),
                );
            }
        }
        match scene.composition() {
            Some(StoredComposition::Newer { .. }) => notes.push(
                kit::notice(Tone::Info, tr(bardo, Text::ComposedNewer), cx)
                    .text_caption()
                    .into_any_element(),
            ),
            Some(StoredComposition::Unreadable { .. }) => notes.push(
                kit::notice(Tone::Warning, tr(bardo, Text::ComposedUnreadable), cx)
                    .text_caption()
                    .into_any_element(),
            ),
            _ => {}
        }
        let locked = busy || view.is_animating();
        // A version's marks clear on *Save*, even of an unchanged form.
        let marked = composed && marks.any();
        let body = form.map(|form| self.render_composed_form(form, view, marked, locked, cx));
        let heading = if form.is_some_and(ComposedForm::is_new) {
            Text::ComposedNew
        } else {
            Text::ComposedTitle
        };
        let mut rest: Vec<InspectorSection> = shows
            .into_iter()
            .map(|shows| InspectorSection::of([shows]).ruled())
            .collect();
        if !notes.is_empty() {
            rest.push(InspectorSection::of(notes).ruled());
        }
        if let Some(body) = body {
            rest.push(
                InspectorSection::new(tr(bardo, heading))
                    .body(kit::field_note(tr(bardo, Text::ComposedHint), cx))
                    .body(body)
                    .ruled(),
            );
        }
        (lead, rest)
    }

    /// The form: its design, its fields in groups (each item its own),
    /// each element's cue and each value's entry, then *Save*.
    fn render_composed_form(
        &self,
        form: &ComposedForm,
        view: &ScenesView,
        marked: bool,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let composed = &view.composed;
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let draft = &form.draft;
        let errors = if form.tried {
            draft.errors()
        } else {
            // Before *Save*, an empty field is not yet wrong.
            let all = draft.errors();
            DraftErrors {
                fields: all
                    .fields
                    .into_iter()
                    .filter(|(_, problem)| *problem != FieldProblem::Required)
                    .collect(),
                poses: Vec::new(),
                // Items over a design's most show at once: Save would
                // refuse them.
                form: all.form.filter(|problem| {
                    !matches!(problem, FormProblem::TooLarge | FormProblem::NoCharacter)
                }),
            }
        };
        let words = composed.words.get(index).map(Vec::as_slice).unwrap_or(&[]);
        let flags = composed.flags.get(index).map(Vec::as_slice).unwrap_or(&[]);
        let saved = form.opened.as_ref().filter(|_| !form.changed());
        let value_items = saved.map(Composition::value_items).unwrap_or_default();
        // The flags of the composition as saved, on the item they are of.
        let flagged = |item: Option<usize>| -> Vec<AnyElement> {
            flags
                .iter()
                .filter(|flag| value_items.get(flag.value).copied().flatten() == item)
                .map(|flag| {
                    kit::field_error(tr(bardo, Text::ComposedFlagName(flag.flag)), cx)
                        .into_any_element()
                })
                .collect()
        };

        // The design.
        let designs = h_flex().child(kit::choice_select(
            format!("composed-design-{index}"),
            Design::ALL.map(|design| tr(bardo, Text::ComposedDesignName(design))),
            Design::ALL
                .into_iter()
                .position(|design| design == draft.design),
            locked,
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(design) = Design::ALL.get(*picked).copied() else {
                    return;
                };
                let first = (this.scenes.as_ref())
                    .filter(|_| design == Design::Character)
                    .map(|view| view.characters.clone());
                this.edit_composed_form(cx, |form| {
                    form.draft = form.draft.clone().with_design(design);
                    if let Some(first) = first {
                        first.pick_first(&mut form.draft.character);
                    }
                    form.picking = None;
                    form.choosing = None;
                    form.character.posing = None;
                });
                // The lines nobody wrote went, and the others moved.
                this.reset_composed_inputs();
            }),
        ));
        let mut groups = vec![FormGroup::new(tr(bardo, Text::ComposedDesignLabel)).body(designs)];

        let is_character = draft.design == Design::Character;
        if is_character {
            groups.extend(self.character_groups(form, view, words, &errors, locked, cx));
        }
        // With no character to show there is nothing to write beside one.
        let writes = !is_character || draft.character.sheet.is_some();

        // The fields, the main ones first, then each item's, then the
        // footnote.
        let field = |field: DraftField| -> Option<FormField> {
            let input = form.inputs.get(&field)?;
            let control = kit::input(input).disabled(locked);
            Some(
                FormField::new(tr(bardo, field_text(draft.design, field)), control)
                    .error(
                        errors
                            .field(field)
                            .map(|problem| problem_text(bardo, problem)),
                    )
                    .hint(
                        field_hint(draft.design, field)
                            .map(|hint| FieldHint::always(tr(bardo, hint))),
                    ),
            )
        };
        let fields = draft.fields();
        let main: Vec<FormField> = fields
            .iter()
            .filter(|(at, _, _)| field_item(*at).is_none() && *at != DraftField::Footnote)
            .filter_map(|(at, _, _)| field(*at))
            .collect();
        let main_name = match is_character {
            true => Text::SceneCharacterTexts,
            false => Text::ComposedDesignName(draft.design),
        };
        let mut main_group = FormGroup::new(tr(bardo, main_name)).fields(main);
        // A key number's and a list's switches.
        let switch = |id: &'static str, text: Text, on: bool, set: fn(&mut ComposedDraft, bool)| {
            kit::checkbox((id, index), tr(bardo, text), on)
                .disabled(locked)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    let checked = *checked;
                    this.edit_composed_form(cx, |form| set(&mut form.draft, checked));
                }))
                .into_any_element()
        };
        let switches: Vec<AnyElement> = match draft.design {
            Design::KeyNumber => vec![
                switch(
                    "composed-count",
                    Text::ComposedCount,
                    draft.count,
                    |d, on| d.count = on,
                ),
                switch(
                    "composed-grouping",
                    Text::ComposedGrouping,
                    draft.grouping,
                    |d, on| d.grouping = on,
                ),
            ],
            Design::Comparison => vec![switch(
                "composed-grouping",
                Text::ComposedGrouping,
                draft.grouping,
                |d, on| d.grouping = on,
            )],
            Design::RankedList => vec![
                switch(
                    "composed-numbered",
                    Text::ComposedNumbered,
                    draft.numbered,
                    |d, on| d.numbered = on,
                ),
                switch(
                    "composed-descending",
                    Text::ComposedDescending,
                    draft.descending,
                    |d, on| d.descending = on,
                ),
            ],
            Design::Title | Design::Timeline | Design::Quote | Design::Character => Vec::new(),
        };
        if !switches.is_empty() {
            main_group = main_group.body(v_flex().gap_1().children(switches));
        }
        let main_slots = [
            CueSlot::Title,
            CueSlot::Subtitle,
            CueSlot::Main,
            CueSlot::By,
        ];
        for slot in draft
            .cue_slots()
            .into_iter()
            .filter(|slot| main_slots.contains(slot))
        {
            main_group = main_group.body(self.cue_row(form, slot, words, composed, locked, cx));
        }
        if draft.entry_slots().contains(&EntrySlot::Main) {
            main_group =
                main_group.body(self.entry_row(form, EntrySlot::Main, composed, locked, cx));
        }
        main_group = main_group.body(v_flex().children(flagged(None)));
        if writes {
            groups.push(main_group);
        }

        let items = match writes {
            true => draft.shown_items().len(),
            false => 0,
        };
        for item in 0..items {
            let item_fields: Vec<FormField> = fields
                .iter()
                .filter(|(at, _, _)| field_item(*at) == Some(item))
                .filter_map(|(at, _, _)| field(*at))
                .collect();
            let name = bardo.text_with(
                Text::ComposedItemName(draft.design),
                &[("n", &(item + 1).to_string())],
            );
            let mut group = FormGroup::new(name).fields(item_fields);
            if draft.can_remove_item() {
                group = group.beside(
                    kit::button(
                        ("composed-remove", index * 100 + item),
                        tr(bardo, Text::ComposedRemoveItem),
                        kit::Rank::Quiet,
                    )
                    .disabled(locked)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.edit_composed_form(cx, |form| {
                                form.draft.remove_item(item);
                                form.picking = None;
                                form.choosing = None;
                            });
                            this.reset_composed_inputs();
                        },
                    )),
                );
            }
            if draft.cue_slots().contains(&CueSlot::Item(item)) {
                group = group.body(self.cue_row(
                    form,
                    CueSlot::Item(item),
                    words,
                    composed,
                    locked,
                    cx,
                ));
            }
            if draft.entry_slots().contains(&EntrySlot::Item(item)) {
                group =
                    group.body(self.entry_row(form, EntrySlot::Item(item), composed, locked, cx));
            }
            group = group.body(v_flex().children(flagged(Some(item))));
            groups.push(group);
        }
        if writes && draft.can_add_item() {
            let add = match is_character {
                true => Text::SceneCharacterAddLine,
                false => Text::ComposedAddItem,
            };
            groups.push(
                FormGroup::unnamed().body(
                    h_flex().child(
                        kit::button(
                            ("composed-add", index),
                            tr(bardo, add),
                            kit::Rank::Secondary,
                        )
                        .disabled(locked)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.edit_composed_form(cx, |form| form.draft.add_item());
                            },
                        )),
                    ),
                ),
            );
        }
        if writes {
            groups.push(FormGroup::unnamed().fields(field(DraftField::Footnote)));
        }

        // *Save* leads while the form holds changes; *Cancel* beside it.
        let changed = form.changed();
        let can_save = writes && (changed || marked);
        let save = kit::buttons()
            .child(
                kit::button(
                    ("composed-save", index),
                    tr(bardo, Text::ComposedSave),
                    kit::lead_if(can_save, kit::Lead::Decision),
                )
                .disabled(locked || !can_save)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.save_composed_form(window, cx);
                })),
            )
            .when(changed || form.unsaved().is_some(), |row| {
                row.child(
                    kit::button(
                        ("composed-cancel", index),
                        tr(bardo, Text::ComposedCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.cancel_composed_form(cx);
                    })),
                )
            })
            .children(
                (form.unsaved().is_some()).then(|| self.unsaved_chip("composed-unsaved", cx)),
            );
        let blocked = (errors.form.as_ref())
            .map(|problem| form_problem_text(bardo, problem))
            // Its row says it too, and may be a screen above.
            .or_else(|| {
                (!errors.poses.is_empty()).then(|| tr(bardo, Text::SceneCharacterPosesNeedWord))
            })
            .map(|says| kit::field_error(says, cx).into_any_element());
        // The form looks as saved: what is not is in a design not picked.
        let elsewhere = (form.opened.as_ref().filter(|_| !changed))
            .map(|opened| form.draft.designs_elsewhere(opened))
            .filter(|designs| !designs.is_empty())
            .map(|designs| {
                let names = designs.iter();
                let names = names.map(|design| bardo.text(Text::ComposedDesignName(*design)));
                let names = names.collect::<Vec<_>>().join(", ");
                let says = bardo.text_with(Text::UnsavedFormElsewhere, &[("designs", &names)]);
                div()
                    .debug_selector(|| "composed-elsewhere".into())
                    .child(kit::notice(Tone::Warning, SharedString::from(says), cx))
            });
        let columns = 1;
        v_flex()
            .min_w_0()
            .gap_3()
            .children(
                groups
                    .into_iter()
                    .enumerate()
                    .map(|(n, group)| kit::form_group(group, n, columns, None, cx)),
            )
            .children(elsewhere)
            .child(
                div()
                    .relative()
                    .child(kit::save_bar(Vec::new(), save, None, blocked))
                    .child(kit::reveal_once(
                        Rc::clone(&form.show_refusal),
                        Some(&self.inspector_scroll),
                    )),
            )
            .into_any_element()
    }

    /// When an element enters: its word, or with the scene, with picking
    /// a word; while picking, the scene's words, those its cue may be on
    /// offered.
    pub(super) fn cue_row(
        &self,
        form: &ComposedForm,
        slot: CueSlot,
        words: &[String],
        composed: &ComposedScenesView,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let id = cue_id(slot);
        // A pose always has its word: it never comes in with the scene.
        let is_pose = matches!(slot, CueSlot::Pose(_));
        let cue = form.draft.cue(slot);
        let holds = cue.is_none_or(|cue| composed.holds(index, cue));
        let word = cue
            .filter(|_| holds)
            .and_then(|cue| words.get(cue.at))
            .map_or_else(
                || match is_pose {
                    true => tr(bardo, Text::SceneCharacterNoWord),
                    false => tr(bardo, Text::ComposedWithTheScene),
                },
                |word| SharedString::from(format!("“{word}”")),
            );
        let picking = form.picking == Some(slot);
        let mut row = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .child(kit::field_note(
                        entering(bardo, form.draft.design, slot),
                        cx,
                    ))
                    .child(div().text_body().child(word)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .when(!words.is_empty(), |line| {
                        line.child(
                            kit::button(
                                ("composed-pick-word", index * 100 + id),
                                tr(bardo, Text::ComposedPickWord),
                                kit::Rank::Quiet,
                            )
                            .selected(picking)
                            .disabled(locked)
                            .when_some(form.led_to(NextButton::PickWord(slot)), |button, next| {
                                button.taking_focus(next)
                            })
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.edit_composed_form(cx, |form| {
                                        form.picking = (!picking).then_some(slot);
                                        form.choosing = None;
                                        form.character.posing = None;
                                    });
                                },
                            )),
                        )
                    })
                    .when(cue.is_some() && !is_pose, |line| {
                        line.child(
                            kit::button(
                                ("composed-clear-cue", index * 100 + id),
                                tr(bardo, Text::ComposedClearCue),
                                kit::Rank::Quiet,
                            )
                            .disabled(locked)
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.edit_composed_form(cx, |form| {
                                        form.draft.set_cue(slot, None);
                                        form.picking = None;
                                        form.lead_to(NextButton::PickWord(slot), window);
                                    });
                                },
                            )),
                        )
                    }),
            );
        if !holds {
            row = row.child(kit::field_error(tr(bardo, Text::ComposedPickAgain), cx));
        }
        if words.is_empty() && cue.is_none() && !is_pose {
            row = row.child(kit::field_note(tr(bardo, Text::ComposedNoWords), cx));
        }
        if picking {
            let range = form.draft.cue_range(slot, words.len());
            let picked = cue.filter(|_| holds).map(|cue| cue.at);
            let prompt = match is_pose {
                true => Text::SceneCharacterPickPrompt,
                false => Text::ComposedPickPrompt,
            };
            row = row
                .child(kit::note_said(prompt, bardo, cx))
                .child(kit::choices(
                    format!("composed-word-{index}-{id}"),
                    words.iter().enumerate().map(|(at, word)| {
                        kit::Segment::from(word.clone()).disabled(
                            locked || !range.contains(&at) || composed.cue_on(index, at).is_none(),
                        )
                    }),
                    picked,
                    cx.listener(move |this, at: &usize, window, cx| {
                        let cue = this
                            .scenes
                            .as_ref()
                            .and_then(|view| view.composed.cue_on(index, *at));
                        this.edit_composed_form(cx, |form| {
                            form.draft.set_cue(slot, cue);
                            form.picking = None;
                            form.lead_to(NextButton::PickWord(slot), window);
                        });
                    }),
                    cx,
                ));
        }
        row.into_any_element()
    }

    /// Which dossier entry a value comes from, with picking one; offered
    /// while the dossier has confirmed entries, or the value names one.
    fn entry_row(
        &self,
        form: &ComposedForm,
        slot: EntrySlot,
        composed: &ComposedScenesView,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let index = form.index;
        let entry = form.draft.entry(slot);
        if composed.entries.is_empty() && entry.is_none() {
            return div().into_any_element();
        }
        let id = match slot {
            EntrySlot::Main => 99,
            EntrySlot::Item(item) => item,
        };
        let choice = entry.and_then(|entry| composed.entry(entry));
        let named = match (entry, choice) {
            (None, _) => tr(bardo, Text::ComposedNoSource),
            (Some(_), Some(choice)) => SharedString::from(entry_name(choice)),
            (Some(_), None) => tr(bardo, Text::ComposedNoSource),
        };
        let choosing = form.choosing == Some(slot);
        let mut row = v_flex().gap_1().child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(kit::field_note(tr(bardo, Text::ComposedSource), cx))
                .child(div().min_w_0().text_body().child(named))
                .when(!composed.entries.is_empty(), |line| {
                    line.child(
                        kit::button(
                            ("composed-pick-entry", index * 100 + id),
                            tr(bardo, Text::ComposedPickSource),
                            kit::Rank::Quiet,
                        )
                        .selected(choosing)
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.edit_composed_form(cx, |form| {
                                    form.choosing = (!choosing).then_some(slot);
                                    form.picking = None;
                                });
                            },
                        )),
                    )
                }),
        );
        if entry.is_some() && choice.is_none() {
            row = row.child(kit::field_error(tr(bardo, Text::ComposedSourceGone), cx));
        }
        if choosing {
            let entries: Vec<_> = std::iter::once(None)
                .chain(composed.entries.iter().map(|choice| Some(choice.id)))
                .collect();
            let names = std::iter::once(tr(bardo, Text::ComposedNoSource)).chain(
                composed
                    .entries
                    .iter()
                    .map(|choice| SharedString::from(entry_name(choice))),
            );
            row = row.child(kit::choices_in_columns(
                format!("composed-entry-{index}-{id}"),
                names,
                entries.iter().position(|choice| *choice == entry),
                1,
                cx.listener(move |this, picked: &usize, _, cx| {
                    if let Some(chosen) = entries.get(*picked).copied() {
                        this.edit_composed_form(cx, |form| {
                            form.draft.set_entry(slot, chosen);
                            form.choosing = None;
                        });
                    }
                }),
                cx,
            ));
        }
        row.into_any_element()
    }
}

/// *Enters on*, after the element's name where its group holds more than
/// one element: "Title · Enters on".
fn entering(bardo: &bardo_app::Bardo, design: Design, slot: CueSlot) -> SharedString {
    let enters = bardo.text(Text::ComposedEntersOn);
    let name = match slot {
        CueSlot::Title => Some(Text::ComposedFieldTitle),
        CueSlot::Subtitle => Some(Text::ComposedFieldSubtitle),
        CueSlot::Main if design == Design::Quote => Some(Text::ComposedFieldQuotation),
        CueSlot::Main => Some(Text::ComposedFieldValue),
        CueSlot::By => Some(Text::ComposedFieldBy),
        CueSlot::Item(_) => None,
        CueSlot::Pose(_) => return tr(bardo, Text::SceneCharacterShowsOn),
    };
    SharedString::from(match name {
        Some(name) => format!("{} · {enters}", bardo.text(name)),
        None => enters.into_owned(),
    })
}

/// A distinct number for each cue slot, for its controls' ids.
fn cue_id(slot: CueSlot) -> usize {
    match slot {
        CueSlot::Title => 90,
        CueSlot::Subtitle => 91,
        CueSlot::Main => 92,
        CueSlot::By => 93,
        CueSlot::Pose(pose) => 80 + pose,
        CueSlot::Item(item) => item,
    }
}

/// An entry as a picker names it: when, then what it says, cut short.
pub(super) fn entry_name(choice: &bardo_app::EntryChoice) -> String {
    const SHOWN: usize = 80;
    let text: String = choice.text.chars().take(SHOWN).collect();
    let text = if choice.text.chars().count() > SHOWN {
        format!("{text}…")
    } else {
        text
    };
    match &choice.when {
        Some(when) => format!("{when} · {text}"),
        None => text,
    }
}

/// What a scene of a video that is no ad, or of an ad, shows when it is
/// composed: a quiet line under the table's scene.
pub(super) fn composed_detail(bardo: &bardo_app::Bardo, scene: &Scene) -> Option<SharedString> {
    let composition = readable(scene).filter(|_| scene.is_composed_scene())?;
    Some(design_line(bardo, composition.design()))
}

/// What a composed scene shows, said by its design: a list has no other
/// words for it, since the prompt it kept is not what it shows.
pub(crate) fn design_line(bardo: &bardo_app::Bardo, design: Design) -> SharedString {
    SharedString::from(format!(
        "{} · {}",
        bardo.text(Text::SceneKindName(
            bardo_app::bardo_domain::SceneKind::Composed
        )),
        bardo.text(Text::ComposedDesignName(design))
    ))
}
