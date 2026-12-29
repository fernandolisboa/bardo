//! What is typed on a custom scene and not saved (#958): what it must show,
//! and a change being asked for. Each stays with its scene, and goes to no
//! other.

use bardo_app::bardo_domain::{
    ChangeOf, CustomScene, Said, Scene, ScenePlanId, SceneText, StoredCustomScene, TypedText,
    UnsavedText,
};
use bardo_app::{ChangeWent, Stage, Text, scene_states};
use gpui_kit::{App, Context, Window};

use super::super::ProjectsScreen;
use super::super::unsaved::Stands;
use super::{Area, Change, CustomForm};

/// Whether something of `custom` was written, or is: what it must show is
/// words from then on, and a field again to write it from scratch.
pub(in super::super) fn is_started(custom: &CustomScene) -> bool {
    custom.has_page() || custom.writing().is_some()
}

/// The version of `custom` whose page is `page`, wherever it is now.
fn version_of(custom: &CustomScene, page: Said) -> Option<ChangeOf> {
    [ChangeOf::InUse, ChangeOf::Waiting, ChangeOf::Attempt]
        .into_iter()
        .find(|of| page_of(custom, *of) == Some(page))
}

fn page_of(custom: &CustomScene, of: ChangeOf) -> Option<Said> {
    custom.version(of).map(|version| Said::of(&version.page))
}

impl Change {
    /// Whether the user typed something in it.
    pub(super) fn edited(&self, cx: &App) -> bool {
        let typed = self.note.typed(cx);
        !typed.trim().is_empty() && typed.trim() != self.over.trim()
    }
}

impl CustomForm {
    pub(super) fn subject_field(&self) -> TypedText {
        TypedText::Scene(self.plan, self.index, SceneText::Subject)
    }

    pub(super) fn change_field(&self, change: &Change) -> TypedText {
        TypedText::Scene(self.plan, self.index, SceneText::Change(change.page))
    }

    /// What is wrong with what `field` was last sent with.
    pub(super) fn wrong_with(&self, field: TypedText) -> Option<Text> {
        let (of, why) = self.wrong?;
        (of == field).then_some(why)
    }

    fn is_of(&self, plan: ScenePlanId, index: usize) -> bool {
        self.plan == plan && self.index == index
    }
}

impl ProjectsScreen {
    /// The form of the custom scene on screen, scene `index`, which keeps
    /// `kept` as its subject: the one open on it follows what the scene
    /// keeps, under what was typed; another is put away, and this scene's
    /// opens with what was left in it.
    pub(super) fn hold_custom_form(
        &mut self,
        (plan, index): (ScenePlanId, usize),
        kept: Option<String>,
        custom: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stays = (self.custom_form.as_ref())
            .is_some_and(|form| form.is_of(plan, index) && (kept.is_some() || form.is_new()))
            // A newer Bardo's has nothing to edit.
            && (kept.is_some() || !custom);
        if !stays {
            self.put_custom_away(cx);
            if kept.is_some() || self.describing(index) {
                self.open_custom_form(plan, index, kept, window, cx);
            }
            return;
        }
        self.follow_the_version(cx);
        let Some(form) = self.custom_form.as_mut().filter(|form| form.kept != kept) else {
            return;
        };
        let edited = form.subject_edited(cx);
        form.kept = kept;
        let now = form.kept.clone().unwrap_or_default();
        let (field, area) = (form.subject_field(), form.subject.text.clone());
        if !edited {
            area.update(cx, |area, cx| area.set_value(now.clone(), window, cx));
            self.unsaved_over(field, now);
        }
    }

    /// The version a change is asked of may be another one now, or gone:
    /// what was typed for one that is gone leaves the form, and is said.
    fn follow_the_version(&mut self, cx: &App) {
        let form = self.custom_form.as_ref();
        let Some((plan, index, page)) =
            form.and_then(|form| Some((form.plan, form.index, form.change.as_ref()?.page)))
        else {
            return;
        };
        let now = (self.scene_of(plan, index).and_then(Scene::custom_scene))
            .and_then(|custom| version_of(custom, page));
        if now.is_none() {
            self.keep_unsaved(cx);
        }
        if let Some(form) = self.custom_form.as_mut() {
            match now {
                Some(now) => {
                    if let Some(change) = form.change.as_mut() {
                        change.of = now;
                    }
                }
                None => form.change = None,
            }
        }
    }

    /// Opens the form of scene `index` with what was left in it.
    fn open_custom_form(
        &mut self,
        plan: ScenePlanId,
        index: usize,
        kept: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = kept.clone().unwrap_or_default();
        let field = TypedText::Scene(plan, index, SceneText::Subject);
        let subject = self.text_to_edit(field, saved);
        let started = self.custom_started_on(index);
        // A change left open comes first: a notice says the other.
        let page = self.unsaved.fields().find_map(|field| match field {
            TypedText::Scene(of, at, SceneText::Change(page)) if (of, at) == (plan, index) => {
                let custom = self.scene_of(plan, index)?.custom_scene()?;
                version_of(custom, page).map(|of| (page, of))
            }
            _ => None,
        });
        let change = page
            .map(|(page, of)| self.change_of((plan, index), (page, of), String::new(), window, cx));
        let mut form = CustomForm {
            index,
            plan,
            kept,
            subject: Area::new(subject, window, cx),
            rewriting: false,
            change,
            wrong: None,
            page_open: false,
            copied: false,
            reveal: std::rc::Rc::default(),
        };
        form.rewriting = started && form.change.is_none() && form.subject_edited(cx);
        self.custom_form = Some(form);
        self.unsaved.touched();
    }

    /// A change of the version `of`, with what was typed for it, or
    /// `opens_with`.
    fn change_of(
        &mut self,
        (plan, index): (ScenePlanId, usize),
        (page, of): (Said, ChangeOf),
        opens_with: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Change {
        let field = TypedText::Scene(plan, index, SceneText::Change(page));
        let text = self.text_to_edit(field, opens_with);
        Change {
            page,
            of,
            over: self.unsaved_was_over(field),
            note: Area::new(text, window, cx),
        }
    }

    /// The fields of the form: what each holds, and what is saved for it.
    pub(in super::super) fn custom_fields(&self, cx: &App) -> Vec<(TypedText, String, String)> {
        let Some(form) = self.custom_form.as_ref() else {
            return Vec::new();
        };
        let subject = (
            form.subject_field(),
            form.subject.typed(cx),
            form.kept.clone().unwrap_or_default(),
        );
        let change = (form.change.as_ref()).map(|change| {
            let field = form.change_field(change);
            (field, change.note.typed(cx), change.over.clone())
        });
        [subject].into_iter().chain(change).collect()
    }

    /// The form leaves the screen: what was typed in it is kept.
    pub(super) fn put_custom_away(&mut self, cx: &App) {
        if self.custom_form.is_some() {
            self.keep_unsaved(cx);
            self.custom_form = None;
        }
    }

    /// As `leave_replanned_form`, for a custom scene's.
    pub(in super::super) fn leave_replanned_custom(&mut self, now: Option<ScenePlanId>, cx: &App) {
        if (self.custom_form.as_ref()).is_some_and(|form| Some(form.plan) != now) {
            self.put_custom_away(cx);
        }
    }

    fn plan_now(&self) -> Option<ScenePlanId> {
        Some(self.scenes.as_ref()?.plan.as_ref()?.id)
    }

    /// Whether something was ever written of custom scene `index`.
    pub(in super::super) fn custom_started_on(&self, index: usize) -> bool {
        (self.plan_now())
            .and_then(|plan| self.scene_of(plan, index)?.custom_scene())
            .is_some_and(is_started)
    }

    /// Whether what scene `index`, not custom yet, must show as one is being
    /// said, on screen or put away.
    pub(in super::super) fn describing(&self, index: usize) -> bool {
        self.custom_form_open(index)
            || self.plan_now().is_some_and(|plan| {
                let field = TypedText::Scene(plan, index, SceneText::Subject);
                self.unsaved.kept(field).is_some()
                    && (self.scene_of(plan, index)).is_some_and(|scene| scene.custom().is_none())
            })
    }

    /// *Custom* was picked for scene `index`, which never was one: its form
    /// opens with what was typed before another kind was picked.
    pub(in super::super) fn open_new_custom_form(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(plan) = self.plan_now() else {
            return;
        };
        if !self.custom_form_open(index) {
            self.put_custom_away(cx);
            let aside = TypedText::Scene(plan, index, SceneText::SubjectAside);
            if let Some(typed) = self.unsaved.kept(aside).cloned() {
                self.keep_text(aside, None);
                let field = TypedText::Scene(plan, index, SceneText::Subject);
                self.keep_text(field, Some(typed));
            }
            self.open_custom_form(plan, index, None, window, cx);
        }
        if let Some(form) = &self.custom_form {
            form.reveal.set(true);
            form.subject.focus(window, cx);
        }
        cx.notify();
    }

    /// Another kind was picked for scene `index`: a new form on it closes,
    /// and what was typed in it waits for *Custom* to be picked again.
    pub(in super::super) fn put_new_custom_aside(&mut self, index: usize, cx: &App) {
        let Some(plan) = self.plan_now().filter(|_| self.describing(index)) else {
            return;
        };
        if self.custom_form_open(index) {
            self.put_custom_away(cx);
        }
        let field = TypedText::Scene(plan, index, SceneText::Subject);
        if let Some(typed) = self.unsaved.kept(field).cloned() {
            self.keep_text(field, None);
            let aside = TypedText::Scene(plan, index, SceneText::SubjectAside);
            self.keep_text(aside, Some(typed));
        }
    }

    /// Where a text of a custom scene is.
    pub(in super::super) fn custom_stands(
        &self,
        (plan, index, text): (ScenePlanId, usize, SceneText),
        in_field: bool,
    ) -> Option<Stands> {
        self.scenes.as_ref()?;
        let Some(scene) = self.scene_of(plan, index) else {
            return Some(Stands::Gone);
        };
        let custom = scene.custom_scene();
        let has_place = match text {
            SceneText::Subject => match scene.is_custom_scene() {
                true => custom.is_some(),
                false => scene.custom().is_none(),
            },
            SceneText::Change(page) => {
                custom.is_some_and(|custom| version_of(custom, page).is_some())
            }
            _ => false,
        };
        if !has_place {
            return Some(Stands::Gone);
        }
        let shown = self.is_shown(index);
        // A new composed form lies over a custom scene, and one being
        // written shows none of its fields.
        let covered =
            (scene.is_custom_scene() && self.composing(index)) || self.is_being_written(index);
        let open = (self
            .custom_form
            .as_ref()
            .filter(|form| form.is_of(plan, index)))
        .is_some_and(|form| match text {
            SceneText::Subject => form.rewriting || !self.custom_started_on(index),
            _ => true,
        });
        Some(match in_field && shown && open && !covered {
            true => Stands::InField,
            false => Stands::Away,
        })
    }

    /// Whether scene `index` is the one the Scenes stage shows.
    pub(in super::super) fn is_shown(&self, index: usize) -> bool {
        (self.scenes.as_ref()).is_some_and(|view| {
            self.shown_scene_index(&scene_states(view, Stage::Scenes)) == Some(index)
        })
    }

    /// Whether a job writes custom scene `index`, which has no fields until
    /// it ends.
    pub(in super::super) fn is_being_written(&self, index: usize) -> bool {
        (self.scenes.as_ref())
            .and_then(|view| view.custom.scene(index))
            .is_some_and(|state| state.being_written)
    }

    /// Whether `field` waits for *Custom* to be picked on its scene, which
    /// shows another kind now.
    pub(in super::super) fn waits_for_custom(&self, field: TypedText) -> bool {
        let TypedText::Scene(plan, index, text) = field else {
            return false;
        };
        (self.scene_of(plan, index)).is_some_and(|scene| match text {
            SceneText::SubjectAside => true,
            SceneText::Subject => {
                !scene.is_custom_scene()
                    && matches!(scene.custom(), Some(StoredCustomScene::Readable(_)))
            }
            _ => false,
        })
    }

    /// Which version `field` asks a change of, unless it is the one in use:
    /// two may be asked for on one scene.
    pub(in super::super) fn version_changed(&self, field: TypedText) -> Option<Text> {
        let TypedText::Scene(plan, index, SceneText::Change(page)) = field else {
            return None;
        };
        match version_of(self.scene_of(plan, index)?.custom_scene()?, page)? {
            ChangeOf::InUse => None,
            ChangeOf::Waiting => Some(Text::SceneNewImage),
            ChangeOf::Attempt => Some(Text::CustomAttemptTitle),
        }
    }

    /// A notice's *Show*: the form of the scene opens on `text`, with the
    /// words kept of it.
    pub(in super::super) fn show_custom_text(
        &mut self,
        (plan, index, text): (ScenePlanId, usize, SceneText),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.waits_for_custom(TypedText::Scene(plan, index, text)) {
            return;
        }
        let Some(scene) = self.scene_of(plan, index) else {
            return;
        };
        let kept = scene.custom_scene().map(|kept| kept.subject().to_owned());
        if scene.is_custom_scene() {
            self.put_new_form_aside(plan, index, cx);
        }
        if (self.custom_form.as_ref()).is_none_or(|form| !form.is_of(plan, index)) {
            self.put_custom_away(cx);
            self.open_custom_form(plan, index, kept, window, cx);
        }
        match text {
            SceneText::Change(page) => {
                let custom = self.scene_of(plan, index).and_then(Scene::custom_scene);
                if let Some(of) = custom.and_then(|custom| version_of(custom, page)) {
                    self.open_change((page, of), String::new(), window, cx);
                }
            }
            _ if self.custom_started_on(index) => self.rewrite(window, cx),
            _ => {}
        }
    }

    /// Opens the change of `of`, with its field in view and ready to type.
    pub(in super::super) fn ask_change(
        &mut self,
        of: ChangeOf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((plan, index)) = self
            .custom_form
            .as_ref()
            .map(|form| (form.plan, form.index))
        else {
            return;
        };
        let custom = self.scene_of(plan, index).and_then(Scene::custom_scene);
        let Some(page) = custom.and_then(|custom| page_of(custom, of)) else {
            return;
        };
        // The texts of a version in another language are what it is asked
        // for, most of the time.
        let language = (of == ChangeOf::InUse).then_some(()).and_then(|()| {
            let view = self.scenes.as_ref()?;
            view.custom.scene(index)?.other_language.then_some(())?;
            let bardo = self.bardo.read(cx);
            let language = bardo.video_graphics_view(view.project.id).ok()?.language;
            let language = bardo.text(Text::ContentLanguageName(language));
            Some(bardo.text_with(Text::CustomChangeLanguage, &[("language", &language)]))
        });
        self.open_change((page, of), language.unwrap_or_default(), window, cx);
    }

    fn open_change(
        &mut self,
        (page, of): (Said, ChangeOf),
        opens_with: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.custom_form.as_ref() else {
            return;
        };
        let at = (form.plan, form.index);
        // One already open keeps what it holds; another's is kept.
        if (form.change.as_ref()).is_none_or(|change| change.page != page) {
            self.keep_unsaved(cx);
            let change = self.change_of(at, (page, of), opens_with, window, cx);
            if let Some(form) = self.custom_form.as_mut() {
                form.change = Some(change);
            }
        }
        self.edit_custom_form(cx, |form| {
            form.rewriting = false;
            form.wrong = None;
            form.reveal.set(true);
        });
        if let Some(change) = self
            .custom_form
            .as_ref()
            .and_then(|form| form.change.as_ref())
        {
            change.note.focus(window, cx);
        }
    }

    /// *Write from scratch*: what the scene must show is a field again. A
    /// change being asked for closes, and what was typed in it is kept.
    pub(in super::super) fn rewrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_unsaved(cx);
        self.edit_custom_form(cx, |form| {
            form.rewriting = true;
            form.change = None;
            form.wrong = None;
            form.reveal.set(true);
        });
        if let Some(form) = &self.custom_form {
            form.subject.focus(window, cx);
        }
    }

    /// *Cancel*, of the field that holds `field`: the form opens again on
    /// what the scene keeps, with what the other field holds.
    pub(super) fn cancel_custom_text(&mut self, field: TypedText, cx: &mut Context<Self>) {
        self.close_custom_text(field, cx);
        self.settle_text(field);
        self.keep_unsaved(cx);
        cx.notify();
    }

    /// `field` is about to be discarded: the form that holds it closes, with
    /// what the other field holds kept.
    pub(in super::super) fn close_custom_text(&mut self, field: TypedText, cx: &App) {
        let holds = (self.custom_fields(cx).iter()).any(|(of, ..)| *of == field);
        if holds {
            self.put_custom_away(cx);
        }
    }

    /// What was typed as the change of version `of` of scene `index`.
    pub(in super::super) fn change_asked(
        &self,
        index: usize,
        of: ChangeOf,
        cx: &App,
    ) -> Option<String> {
        let field = self.change_named(index, of)?;
        let fields = self.custom_fields(cx);
        let open = fields.into_iter().find(|(open, ..)| *open == field);
        open.map(|(_, typed, _)| typed)
            .or_else(|| Some(self.unsaved.kept(field)?.text.clone()))
    }

    fn change_named(&self, index: usize, of: ChangeOf) -> Option<TypedText> {
        let plan = self.plan_now()?;
        let page = page_of(self.scene_of(plan, index)?.custom_scene()?, of)?;
        Some(TypedText::Scene(plan, index, SceneText::Change(page)))
    }

    /// The change of version `of` of scene `index` is with its job from here
    /// on: its field closes. Its words stay until the scene has them, for
    /// the job may stop before that, under a name of their own: the same
    /// words typed again are another change.
    pub(in super::super) fn custom_change_sent(&mut self, index: usize, of: ChangeOf, cx: &App) {
        self.keep_unsaved(cx);
        let (Some(field), Some(text)) = (
            self.change_named(index, of),
            self.change_asked(index, of, cx),
        ) else {
            return;
        };
        let TypedText::Scene(plan, index, SceneText::Change(page)) = field else {
            return;
        };
        let over = self.unsaved_was_over(field);
        if let Some(form) = self.custom_form.as_mut()
            && (form.change.as_ref()).is_some_and(|change| form.change_field(change) == field)
        {
            form.change = None;
            form.wrong = None;
        }
        self.keep_text(field, None);
        let sent = TypedText::Scene(plan, index, SceneText::ChangeSent(page));
        self.keep_text(sent, Some(UnsavedText { text, over }));
        self.keep_unsaved(cx);
    }

    /// Lets go of the words of a change sent once the scene has them, and
    /// gives them back when their job stopped before that.
    pub(in super::super) fn settle_change_sent(&mut self, cx: &App) {
        let Some(view) = self.scenes.as_ref() else {
            return;
        };
        let last = view.custom.change_sent.clone();
        let kept: Vec<TypedText> = self.unsaved.fields().collect();
        for field in kept {
            let TypedText::Scene(plan, index, SceneText::ChangeSent(page)) = field else {
                continue;
            };
            let Some(sent) = self.unsaved.kept(field).cloned() else {
                continue;
            };
            let went = (last.as_ref())
                .filter(|last| last.scene == index && last.note.trim() == sent.text.trim())
                .map(|last| last.went);
            match went {
                Some(ChangeWent::Waiting) => {}
                Some(ChangeWent::Used) => self.settle_text(field),
                // With no such job, nothing says that they were used.
                Some(ChangeWent::Unused) | None => {
                    let back = TypedText::Scene(plan, index, SceneText::Change(page));
                    if self.unsaved.kept(back).is_none() {
                        self.settle_text(field);
                        self.keep_text(back, Some(sent));
                        // The form opens again, on them, unless it holds
                        // something else: a notice says them then.
                        if (self.custom_form.as_ref()).is_some_and(|form| {
                            form.is_of(plan, index) && form.change.is_none() && !form.rewriting
                        }) {
                            self.put_custom_away(cx);
                        }
                    }
                }
            }
        }
    }

    /// The version the change on screen is of, when the scene has others.
    pub(super) fn change_version(&self, change: &Change, index: usize) -> Option<Text> {
        let custom = self.scene_of(self.plan_now()?, index)?.custom_scene()?;
        let versions = [ChangeOf::InUse, ChangeOf::Waiting, ChangeOf::Attempt];
        let others =
            (versions.into_iter()).any(|of| of != change.of && custom.version(of).is_some());
        others.then_some(match change.of {
            ChangeOf::InUse => Text::SceneCurrentImage,
            ChangeOf::Waiting => Text::SceneNewImage,
            ChangeOf::Attempt => Text::CustomAttemptTitle,
        })
    }

    #[cfg(test)]
    pub(in super::super) fn change_says(&self) -> Option<Text> {
        let form = self.custom_form.as_ref()?;
        self.change_version(form.change.as_ref()?, form.index)
    }
}
