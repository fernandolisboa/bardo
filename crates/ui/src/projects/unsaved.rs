//! What is typed on a video's stages and not saved (#951, #953): the
//! script, a scene's prompt, a post's texts and the others `TypedText`
//! names. It is kept with its video as it is typed, so no way out of it
//! loses any: another video, another place, closing Bardo. It is there when
//! the video opens again, still not saved, until the user saves or discards
//! it.

use std::time::{Duration, Instant};

use bardo_app::bardo_domain::{
    BriefWord, CameraField, CardLine, ChatTarget, Network, PlacementText, PostText, Scene,
    ScenePlanId, SceneText, ThumbnailText, TypedText, UnsavedText, VideoProjectId, lined_script,
};
use bardo_app::{KeptDraft, PostLack, ScriptError, Stage, Text, ThreeDDraft, scene_states};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Div, SharedString, Window, div,
};

use super::ProjectsScreen;
use super::export::split_tags;
pub(super) use crate::aside::Stands;
use crate::aside::Words;
use crate::dossier::{is_sent, words_of};
use crate::kit::{self, Scrolls as _, TextRoles as _, Tone};
use crate::parts::{Action, Notice};
use crate::shell::tr;

/// How long typed text waits to be kept: a write for every so much typing,
/// not one a letter. Leaving the video or closing Bardo does not wait.
pub(super) const KEEP_AFTER: Duration = Duration::from_secs(1);

/// A text not saved, as last seen.
struct Kept {
    field: TypedText,
    /// `None` once it was saved or discarded.
    text: Option<UnsavedText>,
    /// Whether the disk says the same.
    on_disk: bool,
}

/// The typed texts of the video in the fields.
#[derive(Default)]
pub(super) struct Unsaved {
    /// The video whose texts the fields hold.
    of: Option<VideoProjectId>,
    /// Its texts not saved: those in the fields and those in none now (the
    /// post of a network that is not shown).
    kept: Vec<Kept>,
    /// The saved text the edits of each field started from.
    over: Vec<(TypedText, String)>,
    /// The fields filled since the video opened: what was kept of them went
    /// in then, and does not come back over what was saved since.
    filled: Vec<TypedText>,
    /// When what was typed since is kept.
    due: Option<Instant>,
    /// Whether the script as saved is shown over the edits made on an
    /// earlier one.
    comparing: bool,
    /// Whether the editors that open on a click were opened again on what
    /// was kept of them.
    reopened: bool,
    /// What could not be kept of videos no longer in the fields.
    held: Vec<(VideoProjectId, TypedText, Option<UnsavedText>)>,
}

/// Whether nothing is left to keep: it was kept, or its video is gone and
/// took what was typed on it along.
fn kept(result: Result<(), ScriptError>) -> bool {
    matches!(result, Ok(()) | Err(ScriptError::ProjectNotFound))
}

/// Whether `field` holding `typed` is as `saved`, by what saving it keeps.
fn same(field: TypedText, typed: &str, saved: &str) -> bool {
    match field {
        TypedText::Post(_, PostText::Tags) => split_tags(typed) == split_tags(saved),
        TypedText::Post(..) | TypedText::Thumbnail(_) => typed == saved,
        // Kept on one line, with its spaces collapsed.
        TypedText::Placement(_) => typed.split_whitespace().eq(saved.split_whitespace()),
        // Nothing asked for is nothing to keep, whatever it opened with.
        TypedText::Scene(_, _, SceneText::Change(_)) if typed.trim().is_empty() => true,
        _ => typed.trim() == saved.trim(),
    }
}

/// Whether `field` is no text of the video: it is sent, never saved.
fn only_sent(field: TypedText) -> bool {
    match field {
        TypedText::ScriptNote | TypedText::Scene(_, _, SceneText::Chat(_)) => true,
        TypedText::Dossier(of) => is_sent(of),
        _ => false,
    }
}

/// The stage a text is typed on.
fn stage_of(field: TypedText) -> Stage {
    match field {
        TypedText::Script | TypedText::ScriptNote | TypedText::MusicPrompt => Stage::Script,
        TypedText::Brief(_) => Stage::Brief,
        TypedText::Dossier(_) => Stage::Dossier,
        // The planner goes by it; its field is in the video's settings.
        TypedText::Appears(_) => Stage::Scenes,
        // The editor keeps and shows its own (#1013).
        TypedText::Bridge(..) => Stage::Edit,
        TypedText::Card(_) => Stage::Scenes,
        TypedText::Scene(_, _, text) => scene_stage(text),
        TypedText::Take(..) => Stage::Capture,
        TypedText::Placement(_)
        | TypedText::Thumbnail(_)
        | TypedText::Post(..)
        | TypedText::Chapter(..) => Stage::Publish,
    }
}

/// The stage whose inspector edits `text` of a scene.
pub(super) fn scene_stage(text: SceneText) -> Stage {
    match text {
        SceneText::Motion | SceneText::Camera(_) | SceneText::Chat(ChatTarget::Clip) => {
            Stage::Clips
        }
        SceneText::Image
        | SceneText::Chat(ChatTarget::Image)
        | SceneText::Cast(_)
        | SceneText::Place(_)
        | SceneText::Composed
        | SceneText::ThreeD
        | SceneText::Subject
        | SceneText::SubjectAside
        | SceneText::ScriptSubject
        | SceneText::Change(_)
        | SceneText::ChangeSent(_) => Stage::Scenes,
    }
}

impl Unsaved {
    /// What was kept of `field` when the video opened, or since.
    pub(super) fn kept(&self, field: TypedText) -> Option<&UnsavedText> {
        let kept = self.kept.iter().find(|kept| kept.field == field);
        kept.and_then(|kept| kept.text.as_ref())
    }

    fn set(&mut self, field: TypedText, text: Option<UnsavedText>) {
        if self.kept(field) == text.as_ref() {
            return;
        }
        self.kept.retain(|kept| kept.field != field);
        self.kept.push(Kept {
            field,
            text,
            on_disk: false,
        });
    }

    /// The texts kept.
    pub(super) fn fields(&self) -> impl Iterator<Item = TypedText> {
        (self.kept.iter())
            .filter(|kept| kept.text.is_some())
            .map(|kept| kept.field)
    }

    fn over(&self, field: TypedText) -> Option<&str> {
        let over = self.over.iter().find(|(of, _)| *of == field);
        over.map(|(_, over)| over.as_str())
    }

    fn set_over(&mut self, field: TypedText, over: String) {
        self.over.retain(|(of, _)| *of != field);
        self.over.push((field, over));
    }

    /// Whether `field` is filled for the first time since the video opened.
    fn first_fill(&mut self, field: TypedText) -> bool {
        let first = !self.filled.contains(&field);
        if first {
            self.filled.push(field);
        }
        first
    }

    /// Something was typed, or a field was filled.
    pub(super) fn touched(&mut self) {
        self.due.get_or_insert_with(|| Instant::now() + KEEP_AFTER);
    }

    /// Whether something typed is only in memory.
    pub(super) fn holds_some(&self) -> bool {
        !self.held.is_empty() || self.kept.iter().any(|kept| !kept.on_disk)
    }

    pub(super) fn is_due(&self) -> bool {
        self.due.is_some_and(|due| due <= Instant::now())
    }

    /// `field` is about to be filled with `stored`, saved for it, over
    /// `loaded`, which was. What it holds then: `None` leaves it as it is,
    /// with edits not saved that stay when the text changes under them.
    pub(super) fn fill(
        &mut self,
        field: TypedText,
        typed: &str,
        loaded: Option<&str>,
        stored: &str,
    ) -> Option<String> {
        self.touched();
        if self.first_fill(field)
            && let Some(kept) = self.kept(field).cloned()
            && !same(field, &kept.text, stored)
        {
            self.set_over(field, kept.over);
            return Some(kept.text);
        }
        if loaded.is_some_and(|loaded| !same(field, typed, loaded)) && !same(field, typed, stored) {
            return None;
        }
        self.set_over(field, stored.to_owned());
        (typed != stored).then(|| stored.to_owned())
    }
}

impl ProjectsScreen {
    /// The fields that hold a saved text now, but for the Script stage's:
    /// what each holds, and what is saved for it.
    fn fields_now(&self, cx: &App) -> Vec<(TypedText, String, String)> {
        let mut fields = Vec::new();
        if let Some(saved) = &self.brief_loaded {
            let typed = self.brief_typed(cx);
            fields.extend([
                (TypedText::Brief(BriefWord::Offer), typed.0, saved.0.clone()),
                (
                    TypedText::Brief(BriefWord::CallToAction),
                    typed.1,
                    saved.1.clone(),
                ),
                (TypedText::Brief(BriefWord::Link), typed.2, saved.2.clone()),
            ]);
        }
        if let Some([primary, headline]) = self.placements.fields(cx) {
            fields.extend([
                (
                    TypedText::Placement(PlacementText::Primary),
                    primary.0,
                    primary.1,
                ),
                (
                    TypedText::Placement(PlacementText::Headline),
                    headline.0,
                    headline.1,
                ),
            ]);
        }
        if let Some(saved) = &self.card_loaded {
            let typed = self.card_typed(cx);
            fields.extend([
                (
                    TypedText::Card(CardLine::Headline),
                    typed.0,
                    saved.0.clone(),
                ),
                (
                    TypedText::Card(CardLine::SecondLine),
                    typed.1,
                    saved.1.clone(),
                ),
            ]);
        }
        // A Short's post has neither card: what was typed in one before the
        // video became a Short has no field.
        if let Some(saved) = &self.thumbnail_loaded
            && self.thumbnail.as_ref().is_some_and(|view| view.long)
        {
            let typed = self.thumbnail_typed(cx);
            fields.extend([
                (
                    TypedText::Thumbnail(ThumbnailText::Text),
                    typed.0,
                    saved.0.clone(),
                ),
                (
                    TypedText::Thumbnail(ThumbnailText::Prompt),
                    typed.1,
                    saved.1.clone(),
                ),
            ]);
        }
        if let Some((network, saved)) = &self.metadata_loaded {
            let post = |text| TypedText::Post(*network, text);
            fields.extend([
                (
                    post(PostText::Title),
                    self.metadata_title.read(cx).value().to_string(),
                    saved.title.clone(),
                ),
                (
                    post(PostText::Description),
                    self.metadata_description.read(cx).value().to_string(),
                    saved.description.clone(),
                ),
                (
                    post(PostText::Tags),
                    self.metadata_tags.read(cx).value().to_string(),
                    saved.tags.join(", "),
                ),
            ]);
        }
        if let Some((plan, index, text)) = self.editing_scene
            && let Some(saved) = self.scene_text(index, text)
        {
            let typed = self.scene_editor.read(cx).value().to_string();
            fields.push((TypedText::Scene(plan, index, text), typed, saved));
        }
        fields.extend(self.custom_fields(cx));
        if let Some((field, saved)) = self.take_edited() {
            let typed = self.take_prompt_editor.read(cx).value().to_string();
            fields.push((field, typed, saved));
        }
        if let Some(start) = self.chapter_editing
            && self.chapters.as_ref().is_some_and(|view| view.long)
            && let Some((field, saved)) = self.chapter_field(start).zip(self.chapter_named(start))
        {
            let typed = self.chapter_title.read(cx).value().to_string();
            fields.push((field, typed, saved));
        }
        fields
    }

    /// The Script stage's, whose fields fill themselves; a field with
    /// nothing saved to type over is not among them, and what is kept of it
    /// stays as it is.
    fn script_fields(&self, cx: &App) -> Vec<(TypedText, Option<UnsavedText>)> {
        let mut fields = Vec::new();
        if self.loaded.is_some() {
            let over = self.unsaved.over(TypedText::Script).unwrap_or_default();
            let unsaved = self.script_unsaved(cx).then(|| UnsavedText {
                text: self.typed_script(cx),
                over: over.to_owned(),
            });
            fields.push((TypedText::Script, unsaved));
        }
        if (self.view.as_ref()).is_some_and(|view| view.script.is_some()) {
            let note = self.typed_script_note(cx);
            // One that was sent is with its job from there on (#854).
            let sent = self
                .note_sent
                .as_ref()
                .is_some_and(|(_, sent)| *sent == note);
            let unsaved = (!note.is_empty() && !sent).then(|| UnsavedText {
                text: note,
                over: String::new(),
            });
            fields.push((TypedText::ScriptNote, unsaved));
        }
        if let Some(saved) = &self.music_loaded {
            let unsaved = self.music_unsaved(cx).then(|| UnsavedText {
                text: self.music_editor.read(cx).value().to_string(),
                over: saved.clone(),
            });
            fields.push((TypedText::MusicPrompt, unsaved));
        }
        fields
    }

    /// Whether `field` is a form another version of Bardo kept in a way this
    /// one cannot read: it stays, said in a notice, until it is discarded or
    /// the form is filled in again.
    pub(super) fn is_unreadable(&self, field: TypedText) -> bool {
        let reads = |text: &UnsavedText| match field {
            TypedText::Scene(_, _, SceneText::Composed) => KeptDraft::read(&text.text).is_some(),
            TypedText::Scene(_, _, SceneText::ThreeD) => ThreeDDraft::read(&text.text).is_some(),
            _ => true,
        };
        !self.unsaved.kept(field).is_none_or(reads)
    }

    /// What each field on the stages holds that is not saved.
    fn unsaved_in_fields(&self, cx: &App) -> Vec<(TypedText, Option<UnsavedText>)> {
        let mut fields = self.script_fields(cx);
        // With nothing in it to keep, one kept that cannot be read stays.
        fields.extend(
            (self.composed_form.iter())
                .map(|form| (form.field(), form.unsaved()))
                .chain((self.three_d_form.iter()).map(|form| (form.field(), form.unsaved())))
                .filter(|(field, unsaved)| unsaved.is_some() || !self.is_unreadable(*field)),
        );
        fields.extend(
            self.fields_now(cx)
                .into_iter()
                .map(|(field, typed, saved)| {
                    let unsaved = (!same(field, &typed, &saved)).then(|| UnsavedText {
                        text: typed,
                        over: self.unsaved.over(field).unwrap_or(&saved).to_owned(),
                    });
                    (field, unsaved)
                }),
        );
        fields.extend(self.chat_typed(cx));
        fields.extend(self.panel_fields(cx));
        fields
    }

    /// The dossier's and who appears', whose panels alone know what they
    /// hold. What is kept of a field they no longer have words for was
    /// saved or let go of there.
    fn panel_fields(&self, cx: &App) -> Vec<(TypedText, Option<UnsavedText>)> {
        let mut fields = Vec::new();
        let Some(id) = self.unsaved.of else {
            return fields;
        };
        let who = self.who_appears.read(cx);
        if who.holds() == Some(id) {
            let typed = who.typed(cx).into_iter();
            fields.extend(typed.map(|(item, words)| (TypedText::Appears(item), words)));
        }
        let dossier = self.dossier.read(cx);
        if dossier.holds() == Some(id) {
            let typed = dossier.typed(cx).into_iter();
            fields.extend(typed.map(|(of, words)| (TypedText::Dossier(of), Some(words))));
            let gone: Vec<_> = (self.kept_of_dossier())
                .map(|(of, _)| TypedText::Dossier(of))
                .filter(|kept| fields.iter().all(|(field, _)| field != kept))
                .collect();
            fields.extend(gone.into_iter().map(|field| (field, None)));
        }
        fields
    }

    fn kept_of_dossier(&self) -> impl Iterator<Item = Words> {
        self.unsaved
            .kept
            .iter()
            .filter_map(|kept| match kept.field {
                TypedText::Dossier(of) => Some((of, kept.text.clone()?)),
                _ => None,
            })
    }

    /// The dossier shows the video that just opened: what was kept of its
    /// words goes in their fields.
    pub(super) fn fill_dossier(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dossier.read(cx).holds() == self.unsaved.of {
            return;
        }
        let kept = self.kept_of_dossier().collect();
        (self.dossier).update(cx, |panel, cx| panel.take_kept(kept, window, cx));
    }

    /// The same of who appears.
    pub(super) fn fill_who_appears(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.who_appears.read(cx).holds() == self.unsaved.of {
            return;
        }
        let kept = (self.unsaved.kept.iter())
            .filter_map(|kept| match kept.field {
                TypedText::Appears(item) => Some((item, kept.text.as_ref()?.text.clone())),
                _ => None,
            })
            .collect();
        (self.who_appears).update(cx, |panel, cx| panel.take_kept(kept, window, cx));
    }

    /// Something was typed in a panel, or was saved there.
    pub(super) fn panel_moved(&mut self, cx: &mut Context<Self>) {
        let moved = (self.panel_fields(cx).iter())
            .any(|(field, words)| self.unsaved.kept(*field) != words.as_ref());
        if moved {
            self.unsaved.touched();
            cx.notify();
        }
    }

    /// Every text of the video not saved, as it is now: whether it is in
    /// its field, and what it says.
    fn unsaved_now(&self, cx: &App) -> Vec<(TypedText, bool, UnsavedText)> {
        let fields = self.unsaved_in_fields(cx);
        let away = (self.unsaved.kept.iter())
            .filter(|kept| fields.iter().all(|(field, _)| *field != kept.field))
            // One sent is with its job: nothing of it is left to send.
            .filter(|kept| !matches!(kept.field, TypedText::Scene(_, _, SceneText::ChangeSent(_))))
            .filter_map(|kept| Some((kept.field, false, kept.text.clone()?)));
        let away: Vec<_> = away.collect();
        (fields.into_iter())
            .filter_map(|(field, text)| Some((field, true, text?)))
            .chain(away)
            .collect()
    }

    /// The stages that hold a text not saved. What should change in the
    /// script is no text of the video: it is sent, never saved.
    pub(super) fn unsaved_stages(&self, cx: &App) -> Vec<Stage> {
        (self.unsaved_now(cx).into_iter())
            .filter(|(field, ..)| !only_sent(*field))
            .map(|(field, ..)| self.said_on(field))
            .collect()
    }

    /// The stages whose edits can still be saved. A change asked for of a
    /// custom scene is sent, never saved.
    pub(super) fn stages_to_save(&self, cx: &App) -> Vec<Stage> {
        (self.unsaved_now(cx).into_iter())
            .filter(|(field, in_field, _)| {
                !only_sent(*field)
                    && !matches!(field, TypedText::Scene(_, _, SceneText::Change(_)))
                    && self.stands(*field, *in_field, cx) != Some(Stands::Gone)
            })
            .map(|(field, ..)| self.said_on(field))
            .collect()
    }

    /// The stage that says `field` is not saved: its own, or the one before
    /// while its own cannot be opened.
    fn said_on(&self, field: TypedText) -> Stage {
        match stage_of(field) {
            // A take's have no stage once its capture is gone.
            Stage::Capture
                if (self.narration.as_ref()).is_none_or(|view| view.capture.is_none()) =>
            {
                Stage::Narration
            }
            // Scenes planned again have no picture to animate yet.
            Stage::Clips
                if (self.scenes.as_ref())
                    .and_then(|view| view.plan.as_ref())
                    .is_none_or(|plan| !plan.scenes().iter().any(Scene::can_animate)) =>
            {
                Stage::Scenes
            }
            stage => stage,
        }
    }

    /// Whether a text of the post of a network `of` picks is not saved,
    /// shown or not: YouTube's has the thumbnail and the chapters too. One
    /// left over is of no post.
    fn post_unsaved(&self, of: impl Fn(Network) -> bool, cx: &App) -> bool {
        (self.unsaved_now(cx).iter()).any(|(field, in_field, _)| {
            let network = match field {
                TypedText::Post(network, _) => *network,
                TypedText::Thumbnail(_) | TypedText::Chapter(..) => Network::YouTube,
                _ => return false,
            };
            of(network) && self.stands(*field, *in_field, cx) != Some(Stands::Gone)
        })
    }

    /// Whether any network's post has texts not saved, shown or not.
    pub(super) fn posts_unsaved(&self, cx: &App) -> bool {
        self.post_unsaved(|_| true, cx)
    }

    /// Whether the post of `network` has texts not saved, shown or not.
    pub(super) fn network_unsaved(&self, network: Network, cx: &App) -> bool {
        self.post_unsaved(|of| of == network, cx)
    }

    /// As `network_unsaved`, for what is written with the post alone.
    pub(super) fn post_texts_unsaved(&self, network: Network, cx: &App) -> bool {
        (self.unsaved_now(cx).iter()).any(|(field, in_field, _)| {
            matches!(field, TypedText::Post(of, _) if *of == network)
                && self.stands(*field, *in_field, cx) != Some(Stands::Gone)
        })
    }

    /// Whether the post on screen has texts not saved.
    pub(super) fn shown_post_unsaved(&self, cx: &App) -> bool {
        let view = self.export_view.as_ref();
        (view.and_then(|view| self.shown_network(view)))
            .is_some_and(|target| self.post_unsaved(|network| network == target.network, cx))
    }

    /// Whether the texts for the ad manager are not saved.
    pub(super) fn placements_unsaved(&self, cx: &App) -> bool {
        (self.unsaved_now(cx).iter())
            .any(|(field, in_field, _)| *in_field && matches!(field, TypedText::Placement(_)))
    }

    /// Keeps what is typed and not saved with its video, and lets go of
    /// what was saved or discarded. What could not be kept is said, and
    /// tried again in a while.
    pub(super) fn keep_unsaved(&mut self, cx: &App) {
        self.unsaved.due = None;
        // Edits from now on are made on what is saved now.
        if self.loaded.is_some() && !self.script_unsaved(cx) {
            self.edits_start_here();
        }
        for (field, typed, saved) in self.fields_now(cx) {
            if same(field, &typed, &saved) {
                self.unsaved.set_over(field, saved);
            }
        }
        // The older ones first: what is in the fields comes after them.
        let bardo = self.bardo.read(cx);
        self.unsaved.held.retain(|held| {
            let (id, field, text) = held;
            !kept(bardo.keep_unsaved_text(*id, *field, text.as_ref()))
        });
        if let Some(id) = self.unsaved.of {
            for (field, text) in self.unsaved_in_fields(cx) {
                self.unsaved.set(field, text);
            }
            for text in &mut self.unsaved.kept {
                text.on_disk = text.on_disk
                    || kept(bardo.keep_unsaved_text(id, text.field, text.text.as_ref()));
            }
            (self.unsaved.kept).retain(|kept| kept.text.is_some() || !kept.on_disk);
        }
        if self.unsaved.holds_some() {
            self.unsaved.touched();
            self.error = Some(Text::UnsavedNotKept);
        } else if self.error == Some(Text::UnsavedNotKept) {
            self.error = None;
        }
    }

    /// Edits of the script from now on are made on the one saved.
    pub(super) fn edits_start_here(&mut self) {
        let saved = self.loaded.clone().unwrap_or_default();
        self.unsaved.set_over(TypedText::Script, saved);
        self.unsaved.comparing = false;
    }

    /// Edits that were discarded are on the page again, made on `over`.
    pub(super) fn edits_are_back(&mut self, over: String) {
        self.unsaved.set_over(TypedText::Script, over);
    }

    /// Discards the edits of the script: the page is to be filled with the
    /// one saved, and what is kept of them goes once it is. Undo brings them
    /// back while the video is open.
    pub(super) fn drop_script_edits(&mut self, cx: &App) {
        let text = self.editor.read(cx).value();
        let over = self.unsaved.over(TypedText::Script).unwrap_or_default();
        self.page.discards(&text, over.to_owned());
        self.loaded = None;
    }

    /// `field`, of an editor that closes, was saved or discarded.
    pub(super) fn settle_text(&mut self, field: TypedText) {
        self.keep_text(field, None);
    }

    /// `text` is what is kept of `field`, which nothing on screen holds.
    pub(super) fn keep_text(&mut self, field: TypedText, text: Option<UnsavedText>) {
        self.unsaved.set(field, text);
        self.unsaved.touched();
    }

    /// The fields of the texts `which` names are about to go, or to show
    /// another's: what they hold is kept, and goes in again when they are
    /// back.
    pub(super) fn put_away(&mut self, which: fn(TypedText) -> bool, cx: &App) {
        self.keep_unsaved(cx);
        self.unsaved.filled.retain(|field| !which(*field));
    }

    /// Keeps the texts of the video in the fields, which is about to leave
    /// them. What cannot be kept now is held until it can.
    pub(super) fn leave_texts(&mut self, cx: &mut Context<Self>) {
        self.keep_unsaved(cx);
        self.drop_composed_form(cx);
        self.custom_form = None;
        self.drop_three_d_form(cx);
        self.scene_chat.reset();
        let Unsaved {
            of,
            kept,
            mut held,
            due,
            ..
        } = std::mem::take(&mut self.unsaved);
        for text in kept.into_iter().filter(|kept| !kept.on_disk) {
            held.extend(of.map(|of| (of, text.field, text.text)));
        }
        self.unsaved = Unsaved {
            held,
            due,
            ..Unsaved::default()
        };
        self.loaded = None;
        self.music_loaded = None;
        self.brief_loaded = None;
        self.card_loaded = None;
        self.thumbnail_loaded = None;
        self.metadata_loaded = None;
        self.placements.leave();
        self.editing_scene = None;
        self.capture.editing_prompt = None;
        self.chapter_editing = None;
    }

    /// The fields are about to be filled for video `id`: what was kept of
    /// it is read. Nothing for the video already in them.
    pub(super) fn enter_texts(&mut self, id: Option<VideoProjectId>, cx: &mut Context<Self>) {
        if self.unsaved.of == id {
            return;
        }
        self.leave_texts(cx);
        self.unsaved.of = id;
        let Some(id) = id else {
            return;
        };
        match self.bardo.read(cx).unsaved_texts(id) {
            Ok(texts) => {
                self.unsaved.kept = (texts.into_iter())
                    // The editor's own (#1013).
                    .filter(|(field, _)| !matches!(field, TypedText::Bridge(..)))
                    .map(|(field, text)| Kept {
                        field,
                        text: Some(text),
                        on_disk: true,
                    })
                    .collect();
            }
            Err(error) => self.error = Some(error.message()),
        }
        // What the disk refused is newer than what it has.
        let (ours, others) = std::mem::take(&mut self.unsaved.held)
            .into_iter()
            .partition(|(of, ..)| *of == id);
        self.unsaved.held = others;
        let ours: Vec<(VideoProjectId, TypedText, Option<UnsavedText>)> = ours;
        for (_, field, text) in ours {
            self.unsaved.set(field, text);
        }
        // Publish opens on a post that waits to be saved.
        if self.selected_network.is_none() {
            self.selected_network = self.unsaved.kept.iter().find_map(|kept| match kept.field {
                TypedText::Post(network, _) if kept.text.is_some() => Some(network),
                _ => None,
            });
        }
    }

    /// Opens again, once a video, the editors that open on a click and have
    /// words kept: a scene's text, a take's prompt, a chapter's title.
    pub(super) fn reopen_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.unsaved.reopened, true) {
            return;
        }
        let kept: Vec<TypedText> = (self.unsaved_now(cx).into_iter())
            .filter(|(field, in_field, _)| {
                !in_field && self.stands(*field, false, cx) == Some(Stands::Away)
            })
            .map(|(field, ..)| field)
            .collect();
        // One scene is shown: the first with something kept.
        let mut placed = false;
        for field in kept {
            let free = match field {
                // The user closed it, or left it: *Show* opens it.
                TypedText::Scene(_, _, SceneText::Chat(_)) => false,
                TypedText::Scene(..) => self.editing_scene.is_none() && !placed,
                TypedText::Take(..) => self.capture.editing_prompt.is_none(),
                TypedText::Chapter(..) => self.chapter_editing.is_none(),
                _ => false,
            };
            match field {
                _ if !free => {}
                // Its editor alone: the page stays where the user left it.
                TypedText::Chapter(start, _) => self.edit_chapter_title(start, window, cx),
                field => {
                    placed |= matches!(field, TypedText::Scene(..));
                    self.open_field(field, window, cx);
                }
            }
        }
    }

    /// The one editor the scenes share opens on the words kept of the scene
    /// on screen, unless it is on that scene and `stage` already: they are
    /// in their field wherever the user comes from.
    pub(super) fn open_kept_scene_text(
        &mut self,
        stage: Stage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = (self.scenes.as_ref())
            .and_then(|scenes| self.shown_scene_index(&scene_states(scenes, stage)));
        let Some(shown) = shown else {
            return;
        };
        // A form opens by itself (`prepare_composed_form`,
        // `prepare_custom_form`, `prepare_three_d_form`).
        let here = |index, text: SceneText| {
            index == shown && !text.has_a_form() && scene_stage(text) == stage
        };
        if (self.editing_scene).is_some_and(|(_, index, text)| here(index, text)) {
            return;
        }
        let kept = (self.unsaved.kept.iter())
            .filter(|kept| kept.text.is_some())
            .map(|kept| kept.field)
            .find(|field| match field {
                TypedText::Scene(_, index, text) => {
                    here(*index, *text) && self.stands(*field, false, cx) == Some(Stands::Away)
                }
                _ => false,
            });
        if let Some(TypedText::Scene(_, index, text)) = kept {
            self.edit_scene(index, text, window, cx);
        }
    }

    /// Why what is paid for waits: the first text not saved, of the scenes'
    /// texts that `goes_by` picks.
    pub(super) fn waits_for(
        &self,
        cx: &App,
        goes_by: impl Fn(usize, SceneText) -> bool,
    ) -> Option<SharedString> {
        let (field, _, unsaved) = (self.unsaved_now(cx).into_iter()).find(|(field, ..)| {
            matches!(field, TypedText::Scene(_, index, text) if goes_by(*index, *text))
                && self
                    .stands(*field, false, cx)
                    .is_some_and(|stands| stands != Stands::Gone)
        })?;
        let name = self.name_of(field, &unsaved, cx);
        let bardo = self.bardo.read(cx);
        let says = match field {
            // Once written it is only written again, never just saved.
            TypedText::Scene(_, index, SceneText::Subject | SceneText::ScriptSubject)
                if (self.code_of(field)).is_some_and(|kind| self.code_started_on(kind, index)) =>
            {
                Text::UnsavedRewriteWaits
            }
            TypedText::Scene(_, _, SceneText::Change(_)) => Text::UnsavedChangeWaits,
            _ => Text::UnsavedPaidWaits,
        };
        let why = bardo.text_with(says, &[("name", &name)]);
        Some(SharedString::from(why))
    }

    /// Opens the field of a text kept, with it.
    pub(super) fn open_field(
        &mut self,
        field: TypedText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match field {
            TypedText::Dossier(of) => {
                let page = self.page_scroll.clone();
                self.dossier.update(cx, |dossier, cx| {
                    dossier.show_words(of, Some(&page), window, cx);
                });
            }
            TypedText::Appears(item) => {
                self.open_settings(window, cx);
                let page = self.settings_scroll.clone();
                self.who_appears.update(cx, |who, cx| {
                    who.show_words(item, &page, window, cx);
                });
            }
            TypedText::Scene(_, index, SceneText::Chat(target)) => {
                self.open_scene_chat(index, target, window, cx);
            }
            TypedText::Scene(_, index, text) => {
                self.edit_scene(index, text, window, cx);
                self.selected_scene = Some(index);
            }
            TypedText::Take(_, index, _) => self.edit_take_prompt(index, window, cx),
            TypedText::Chapter(start, _) => {
                if self.chapter_editing != Some(start) {
                    self.edit_chapter_title(start, window, cx);
                }
                self.show_lacking(PostLack::Chapters, window, cx);
            }
            TypedText::Thumbnail(_) => self.show_lacking(PostLack::Thumbnail, window, cx),
            TypedText::Post(network, _) => {
                self.pick_post(network, window, cx);
                crate::layout::show_in_inspector(bardo_app::Destination::Videos, cx);
            }
            TypedText::Card(_) => {
                if let Some(index) = self.end_card_scene() {
                    self.pick_scene(index, cx);
                }
            }
            _ => {}
        }
    }

    /// What an editor of `field` opens with: the words kept of it, else
    /// `saved`.
    pub(super) fn text_to_edit(&mut self, field: TypedText, saved: String) -> String {
        match self.unsaved.kept(field).cloned() {
            Some(kept) => {
                self.unsaved.set_over(field, kept.over);
                kept.text
            }
            None => {
                self.unsaved.set_over(field, saved.clone());
                saved
            }
        }
    }

    /// Edits of `field` from now on are made on `saved`.
    pub(super) fn unsaved_over(&mut self, field: TypedText, saved: String) {
        self.unsaved.set_over(field, saved);
    }

    /// The text the edits of `field` are made on.
    pub(super) fn unsaved_was_over(&self, field: TypedText) -> String {
        self.unsaved.over(field).unwrap_or_default().to_owned()
    }

    /// Whether the open editor of `field` holds only the text it opened
    /// with, while another was saved since: it has nothing of the user's.
    pub(super) fn opened_on_earlier(&self, field: TypedText, typed: &str, saved: &str) -> bool {
        (self.unsaved.over(field))
            .is_some_and(|over| same(field, typed, over) && !same(field, over, saved))
    }

    /// Whether scene `index`, as it is now, is one `text` is written for:
    /// one drawn, or for its clip one that is animated.
    fn scene_has(&self, index: usize, text: SceneText) -> bool {
        let plan = self.scenes.as_ref().and_then(|view| view.plan.as_ref());
        let Some(scene) = plan.and_then(|plan| plan.scene(index).ok()) else {
            return false;
        };
        match scene_stage(text) {
            Stage::Clips => scene.can_animate(),
            _ => !(scene.shows_composed_shot() || scene.is_found() || scene.is_undrawn()),
        }
    }

    /// Whether a form of what scene `index` is not yet stands over what it
    /// is: its prompt is out of sight, and still what is drawn and moved.
    fn is_under_a_form(&self, index: usize) -> bool {
        self.composing(index) || self.describing(index)
    }

    /// The scene of the ad's end card.
    fn end_card_scene(&self) -> Option<usize> {
        self.end_card.as_ref()?.scene
    }

    /// Whether `field`, which holds its text, is of a scene or a network
    /// other than the one shown.
    fn is_out_of_sight(&self, field: TypedText) -> bool {
        match field {
            TypedText::Card(_) => {
                let shown = (self.scenes.as_ref()).and_then(|scenes| {
                    self.shown_scene_index(&scene_states(scenes, Stage::Scenes))
                });
                shown != self.end_card_scene()
            }
            TypedText::Thumbnail(_) | TypedText::Chapter(..) => {
                let view = self.export_view.as_ref();
                (view.and_then(|view| self.shown_network(view)))
                    .is_some_and(|target| target.network != Network::YouTube)
            }
            _ => false,
        }
    }

    /// Where the text typed for `field` is; `None` while what it was
    /// typed for could not be read.
    fn stands(&self, field: TypedText, in_field: bool, cx: &App) -> Option<Stands> {
        let there = match field {
            // Never kept here: the editor shows its own.
            TypedText::Bridge(..) => return None,
            TypedText::Dossier(of) => return self.dossier.read(cx).stands(of, cx),
            TypedText::Appears(_) => {
                let open = self.bardo.read(cx).video_settings_open(self.project);
                return Some(Stands::of(in_field, open));
            }
            TypedText::Scene(plan, index, text @ SceneText::Chat(_)) => {
                let scenes = self.scenes.as_ref()?;
                let there = (scenes.plan.as_ref())
                    .is_some_and(|now| now.id == plan && now.scene(index).is_ok());
                let shown = self.shown_scene_index(&scene_states(scenes, scene_stage(text)));
                let shown = shown == Some(index) && self.chat_in_sight(cx);
                return Some(Stands::of(there, in_field).on(shown));
            }
            TypedText::Scene(plan, index, SceneText::Composed) => {
                let scenes = self.scenes.as_ref()?;
                let ours = (scenes.plan.as_ref()).is_some_and(|now| now.id == plan)
                    && (self
                        .composed_form
                        .as_ref()
                        .is_some_and(|form| form.field() == field)
                        || self.takes_kept_form(plan, index));
                let shown = self.shown_scene_index(&scene_states(scenes, Stage::Scenes));
                return Some(match ours {
                    false => Stands::Gone,
                    // A new custom form lies over the form of a composed scene.
                    true if in_field && shown == Some(index) && !self.describing(index) => {
                        Stands::InField
                    }
                    true => Stands::Away,
                });
            }
            TypedText::Scene(plan, index, SceneText::ThreeD) => {
                let scenes = self.scenes.as_ref()?;
                let shown = self.shown_scene_index(&scene_states(scenes, Stage::Scenes));
                let covered = self.composing(index) || self.describing(index);
                return Some(match self.has_three_d_form(plan, index) {
                    false => Stands::Gone,
                    true if self.is_unreadable(field) => Stands::Gone,
                    true if in_field && shown == Some(index) && !covered => Stands::InField,
                    true => Stands::Away,
                });
            }
            TypedText::Scene(plan, index, text) if text.has_a_form() => {
                return self.custom_stands((plan, index, text), in_field);
            }
            TypedText::Scene(plan, index, text) => {
                let scenes = self.scenes.as_ref()?;
                let ours = scenes.plan.as_ref().is_some_and(|now| now.id == plan);
                // A scene that shows something else now has no such text.
                if ours && !self.scene_has(index, text) {
                    return Some(Stands::Gone);
                }
                if in_field {
                    let stage = scene_stage(text);
                    let shown = self.shown_scene_index(&scene_states(scenes, stage));
                    let covered = stage == Stage::Scenes && self.is_under_a_form(index);
                    return Some(match shown == Some(index) && !covered {
                        true => Stands::InField,
                        false => Stands::Away,
                    });
                }
                ours && self.scene_text(index, text).is_some()
            }
            _ if in_field => {
                return Some(match self.is_out_of_sight(field) {
                    true => Stands::Away,
                    false => Stands::InField,
                });
            }
            TypedText::Take(_, index, _) => {
                self.narration.as_ref()?;
                self.take_field(index) == Some(field)
            }
            TypedText::Chapter(start, _) => {
                self.chapters.as_ref()?.long && self.chapter_field(start) == Some(field)
            }
            TypedText::Post(network, _) => {
                let view = self.export_view.as_ref()?;
                (view.targets.iter())
                    .any(|target| target.network == network && target.metadata.is_some())
            }
            TypedText::Thumbnail(_) => {
                self.thumbnail.as_ref()?;
                false
            }
            TypedText::Card(_) => {
                self.scenes.as_ref()?;
                false
            }
            TypedText::Brief(_) => {
                self.brief.as_ref()?;
                false
            }
            TypedText::Placement(_) => {
                self.export_view.as_ref()?;
                false
            }
            // The Script stage speaks for itself.
            TypedText::Script | TypedText::ScriptNote | TypedText::MusicPrompt => return None,
        };
        Some(match there {
            true => Stands::Away,
            false => Stands::Gone,
        })
    }

    /// The name of what a text is typed in, as its stage says it.
    fn name_of(&self, field: TypedText, unsaved: &UnsavedText, cx: &App) -> String {
        let bardo = self.bardo.read(cx);
        let nth = |text, index: usize| bardo.text_with(text, &[("n", &(index + 1).to_string())]);
        let label = match field {
            TypedText::Scene(_, index, text) => {
                let scene = nth(Text::UnsavedSceneName, index);
                let label = match text {
                    SceneText::Image => Text::SceneImagePrompt,
                    SceneText::Motion => Text::SceneMotionPrompt,
                    // Said by whom it describes, on the scene.
                    SceneText::Cast(_) => return scene,
                    SceneText::Place(_) => Text::ScenePlace,
                    SceneText::Camera(CameraField::Position) => Text::CameraPosition,
                    SceneText::Camera(CameraField::Lens) => Text::CameraLens,
                    SceneText::Camera(CameraField::Movement) => Text::CameraMovement,
                    SceneText::Camera(CameraField::Learns) => Text::CameraLearns,
                    SceneText::Composed => Text::ComposedTitle,
                    SceneText::ThreeD => Text::ThreeDTitle,
                    SceneText::Subject | SceneText::SubjectAside | SceneText::ScriptSubject => {
                        Text::CustomSubject
                    }
                    SceneText::Change(_) | SceneText::ChangeSent(_) => Text::CustomChangeLabel,
                    SceneText::Chat(ChatTarget::Image) => Text::SceneChatTitle,
                    SceneText::Chat(ChatTarget::Clip) => Text::SceneChatTitleClip,
                };
                let name = format!("{scene} · {}", bardo.text(label));
                return match self.version_changed(field) {
                    Some(version) => format!("{name} · {}", bardo.text(version)),
                    None => name,
                };
            }
            TypedText::Take(_, index, _) => return nth(Text::UnsavedTakeName, index),
            TypedText::Dossier(of) => {
                return self.dossier.read(cx).name_of(&(of, unsaved.clone()), cx);
            }
            TypedText::Appears(item) => {
                let title = bardo.text(Text::WhoAppearsTitle);
                return match self.who_appears.read(cx).name_of(item) {
                    Some(name) => format!("{title} · {name}"),
                    None => title.into_owned(),
                };
            }
            TypedText::Chapter(..) => {
                return bardo.text_with(Text::UnsavedChapterName, &[("title", &unsaved.over)]);
            }
            TypedText::Post(network, text) => {
                let label = match text {
                    PostText::Title => Text::MetadataFieldTitle,
                    PostText::Description => Text::MetadataFieldDescription,
                    PostText::Tags => Text::MetadataFieldTags,
                };
                let network = bardo.text(Text::NetworkName(network));
                return format!("{network} · {}", bardo.text(label));
            }
            TypedText::Brief(BriefWord::Offer) => Text::ProductOffer,
            TypedText::Brief(BriefWord::CallToAction) => Text::ProductCallToAction,
            TypedText::Brief(BriefWord::Link) => Text::BriefLink,
            TypedText::Placement(PlacementText::Primary) => Text::PlacementPrimary,
            TypedText::Placement(PlacementText::Headline) => Text::PlacementHeadline,
            TypedText::Card(CardLine::Headline) => Text::EndCardHeadline,
            TypedText::Card(CardLine::SecondLine) => Text::EndCardSecondLine,
            TypedText::Thumbnail(ThumbnailText::Text) => Text::ThumbnailText,
            TypedText::Thumbnail(ThumbnailText::Prompt) => Text::ThumbnailPrompt,
            TypedText::Script | TypedText::ScriptNote | TypedText::MusicPrompt => {
                Text::StageName(Stage::Script)
            }
            TypedText::Bridge(..) => Text::EditorBridge,
        };
        bardo.text(label).into()
    }

    /// The name of what holds `field` with the texts beside it.
    fn group_of(&self, field: TypedText, unsaved: &UnsavedText, cx: &App) -> String {
        let label = match field {
            TypedText::Post(network, _) => Text::NetworkName(network),
            TypedText::Card(_) => Text::EndCardTitle,
            TypedText::Thumbnail(_) => Text::ThumbnailTitle,
            field => return self.name_of(field, unsaved, cx),
        };
        self.bardo.read(cx).text(label).into()
    }

    /// What `stage` says of the texts not saved that their fields do not
    /// say: one changed under its edits, one out of sight, one left with
    /// nowhere to go.
    pub(super) fn unsaved_notices(&self, stage: Stage, cx: &Context<Self>) -> Vec<Notice> {
        let mut texts = self.unsaved_now(cx);
        // The scenes' in their order, after the rest.
        texts.sort_by_key(|(field, ..)| match field {
            TypedText::Scene(_, index, _) => Some(*index),
            _ => None,
        });
        let here = |field| self.said_on(field) == stage;
        let saved = self.fields_now(cx);
        let mut away: Vec<String> = Vec::new();
        let mut notices = Vec::new();
        for (field, in_field, unsaved) in texts.iter().filter(|(field, ..)| here(*field)) {
            let field = *field;
            let Some(stands) = self.stands(field, *in_field, cx) else {
                continue;
            };
            if let TypedText::Scene(plan, index, text @ (SceneText::Composed | SceneText::ThreeD)) =
                field
            {
                let name = self.name_of(field, unsaved, cx);
                notices.extend(match stands {
                    // What changed on a 3D scene is in its form already.
                    Stands::InField if text == SceneText::ThreeD => None,
                    Stands::InField => self.composition_changed(field, &name, cx),
                    Stands::Away => Some(self.out_of_sight(field, name, cx)),
                    Stands::Gone => Some(self.form_left_over(field, (plan, index), unsaved, cx)),
                });
                continue;
            }
            let now = (saved.iter().find(|(of, ..)| *of == field))
                .map(|(_, _, saved)| saved.as_str())
                .filter(|saved| !same(field, saved, &unsaved.over));
            match (stands, now) {
                (Stands::InField, None) => {}
                (Stands::InField, Some(now)) => {
                    notices.push(self.changed_under(field, unsaved, now, cx));
                }
                (Stands::Away, _) => {
                    // The texts of one card or post say it once.
                    let name = self.group_of(field, unsaved, cx);
                    if !away.contains(&name) {
                        notices.push(self.out_of_sight(field, name.clone(), cx));
                        away.push(name);
                    }
                }
                (Stands::Gone, _) if self.waits_for_custom(field) => {
                    notices.push(self.subject_aside(field, unsaved, cx));
                }
                (Stands::Gone, _) => notices.push(self.left_over(field, unsaved, cx)),
            }
        }
        notices
    }

    fn unsaved_notice(
        &self,
        field: TypedText,
        name: &str,
        (short, text): (Text, Text),
        cx: &App,
    ) -> Notice {
        let bardo = self.bardo.read(cx);
        Notice::new(
            SharedString::from(format!("unsaved-{}", field.code())),
            Tone::Warning,
            bardo.text_with(short, &[("name", name)]),
            bardo.text_with(text, &[("name", name)]),
        )
    }

    fn changed_under(
        &self,
        field: TypedText,
        unsaved: &UnsavedText,
        now: &str,
        cx: &App,
    ) -> Notice {
        let says = (Text::UnsavedReplacedShort, Text::UnsavedReplaced);
        self.unsaved_notice(field, &self.name_of(field, unsaved, cx), says, cx)
            .body(quoted(field, "saved", now, cx))
    }

    fn out_of_sight(&self, field: TypedText, name: String, cx: &Context<Self>) -> Notice {
        // Its fields are back when the writing ends: there is none to show.
        if let TypedText::Scene(_, index, _) = field
            && (self.code_of(field)).is_some_and(|kind| self.is_being_written(kind, index))
        {
            let says = (Text::UnsavedAwayShort, Text::UnsavedWhileWritten);
            return self.unsaved_notice(field, &name, says, cx);
        }
        let says = match field {
            TypedText::Scene(_, _, SceneText::Composed | SceneText::ThreeD) => {
                Text::UnsavedFormAway
            }
            TypedText::Scene(_, _, SceneText::Change(_)) => Text::UnsavedChangeAway,
            TypedText::Scene(_, _, SceneText::Chat(_)) => Text::UnsavedChatAway,
            _ => Text::UnsavedAway,
        };
        self.unsaved_notice(field, &name, (Text::UnsavedAwayShort, says), cx)
            .action(self.show_field(field, cx))
    }

    /// A notice's *Show*.
    pub(super) fn show_field(&self, field: TypedText, cx: &Context<Self>) -> Action {
        Action::on(
            SharedString::from(format!("show-{}", field.code())),
            tr(self.bardo.read(cx), Text::UnsavedShow),
            kit::Rank::Secondary,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.open_field(field, window, cx);
                if let TypedText::Scene(plan, index, text) = field {
                    match text {
                        SceneText::Composed => this.put_new_custom_aside(index, cx),
                        SceneText::ThreeD => {
                            this.put_new_custom_aside(index, cx);
                            this.put_new_form_aside(plan, index, cx);
                        }
                        SceneText::Subject | SceneText::ScriptSubject | SceneText::Change(_) => {
                            this.show_custom_text((plan, index, text), window, cx);
                        }
                        // It waits for *Custom*, on its scene.
                        SceneText::SubjectAside | SceneText::ChangeSent(_) => {}
                        SceneText::Chat(_) => {}
                        text if scene_stage(text) == Stage::Scenes => {
                            this.put_new_custom_aside(index, cx);
                            this.put_new_form_aside(plan, index, cx);
                        }
                        _ => {}
                    }
                    this.pick_scene(index, cx);
                    if matches!(text, SceneText::Chat(_)) {
                        this.write_in_scene_chat(window, cx);
                    }
                }
                crate::layout::fold_attention(cx);
                cx.notify();
            }),
        )
    }

    /// The composition of a scene changed while its form holds edits: what
    /// is new in its texts, where any is.
    fn composition_changed(&self, field: TypedText, name: &str, cx: &App) -> Option<Notice> {
        let texts = self.changed_under_the_form(cx)?;
        let says = (Text::UnsavedReplacedShort, Text::UnsavedFormReplaced);
        let notice = self.unsaved_notice(field, name, says, cx);
        Some(match texts.is_empty() {
            true => notice,
            false => notice.body(quoted(field, "saved", &texts, cx)),
        })
    }

    /// A form with no scene to be on: its scene went when the scenes were
    /// planned again, or shows something else.
    fn form_left_over(
        &self,
        field: TypedText,
        (plan, index): (ScenePlanId, usize),
        unsaved: &UnsavedText,
        cx: &Context<Self>,
    ) -> Notice {
        let there = (self.scenes.as_ref())
            .and_then(|view| view.plan.as_ref())
            .is_some_and(|now| now.id == plan && now.scene(index).is_ok());
        let unreadable = self.is_unreadable(field);
        let in_3d = matches!(field, TypedText::Scene(_, _, SceneText::ThreeD));
        let says = match (unreadable, there) {
            (true, _) => (Text::UnsavedGoneShort, Text::UnsavedFormUnreadable),
            (false, true) if in_3d => (Text::UnsavedAwayShort, Text::ThreeDFormAside),
            (false, true) => (Text::UnsavedAwayShort, Text::UnsavedFormAside),
            (false, false) => (Text::UnsavedGoneShort, Text::UnsavedFormGone),
        };
        let texts = match in_3d {
            true => ThreeDDraft::read(&unsaved.text).map_or_else(String::new, |kept| kept.said()),
            false => self.form_texts(unsaved, cx),
        };
        let mut notice = self.unsaved_notice(field, &self.name_of(field, unsaved, cx), says, cx);
        if !texts.is_empty() {
            notice = notice.body(quoted(field, "left", &texts, cx));
        }
        if there && !unreadable {
            notice = notice.action(self.show_field(field, cx));
        } else if !texts.is_empty() {
            notice = notice.action(self.copy_left_over(field, texts, cx));
        }
        notice.action(self.discard_left_over(field, cx))
    }

    /// What a custom scene must show, typed for a scene that shows another
    /// kind now.
    fn subject_aside(&self, field: TypedText, unsaved: &UnsavedText, cx: &Context<Self>) -> Notice {
        let aside = match field {
            TypedText::Scene(_, _, SceneText::ScriptSubject) => Text::ThreeDSubjectAside,
            _ => Text::UnsavedCustomAside,
        };
        let says = (Text::UnsavedAwayShort, aside);
        let notice = self
            .unsaved_notice(field, &self.name_of(field, unsaved, cx), says, cx)
            .body(quoted(field, "left", &unsaved.text, cx));
        // On its scene already, *Show* would do nothing.
        let shown = matches!(field, TypedText::Scene(_, index, _) if self.is_shown(index));
        let notice = match shown {
            true => notice,
            false => notice.action(self.show_field(field, cx)),
        };
        notice
            .action(self.copy_left_over(field, unsaved.text.clone(), cx))
            .action(self.discard_left_over(field, cx))
    }

    fn left_over(&self, field: TypedText, unsaved: &UnsavedText, cx: &Context<Self>) -> Notice {
        let words = match field {
            TypedText::Dossier(of) => words_of(of, &unsaved.text),
            _ => Some(unsaved.text.clone()),
        };
        let says = match words {
            Some(_) => Text::UnsavedGone,
            None => Text::UnsavedDossierUnreadable,
        };
        let name = self.name_of(field, unsaved, cx);
        let mut notice = self.unsaved_notice(field, &name, (Text::UnsavedGoneShort, says), cx);
        if let Some(words) = words {
            notice = notice
                .body(quoted(field, "left", &words, cx))
                .action(self.copy_left_over(field, words, cx));
        }
        notice.action(self.discard_left_over(field, cx))
    }

    fn copy_left_over(&self, field: TypedText, text: String, cx: &App) -> Action {
        Action::on(
            SharedString::from(format!("copy-{}", field.code())),
            tr(self.bardo.read(cx), Text::MetadataCopy),
            kit::Rank::Secondary,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            },
        )
    }

    fn discard_left_over(&self, field: TypedText, cx: &Context<Self>) -> Action {
        Action::on(
            SharedString::from(format!("discard-{}", field.code())),
            tr(self.bardo.read(cx), Text::UnsavedDiscard),
            kit::Rank::Quiet,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                if matches!(field, TypedText::Thumbnail(_)) {
                    this.revert_thumbnail(window, cx);
                }
                if let TypedText::Scene(plan, index, text) = field {
                    this.editing_scene.take_if(|of| *of == (plan, index, text));
                }
                if let TypedText::Dossier(of) = field {
                    (this.dossier).update(cx, |dossier, cx| dossier.discard(of, window, cx));
                }
                this.close_custom_text(field, cx);
                this.settle_text(field);
                this.keep_unsaved(cx);
                cx.notify();
            }),
        )
    }

    /// The mark of a text not saved, beside its name or its *Save*.
    pub(super) fn unsaved_chip(&self, id: &'static str, cx: &App) -> Div {
        kit::chip(
            Tone::Warning,
            tr(self.bardo.read(cx), Text::ScriptUnsaved),
            cx,
        )
        .debug_selector(move || id.into())
    }

    /// The script saved is `stored`: the page shows it, unless there are
    /// edits not saved. Those stay, and `edits_on_earlier` says so when the
    /// script changed under them.
    pub(super) fn take_stored_script(
        &mut self,
        stored: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // With no script, an empty page to write on (#983) once the user
        // asked for one, or left words on it.
        if stored.is_some() {
            self.page.writing = false;
        } else if self.unsaved.kept(TypedText::Script).is_some() {
            self.page.writing = true;
        }
        let stored = stored.or_else(|| self.page.writing.then(String::new));
        let placeholder = tr(self.bardo.read(cx), Text::ScriptWriteOwnPlaceholder);
        (self.editor).update(cx, |sheet, cx| {
            sheet.set_placeholder(placeholder, window, cx)
        });
        if stored == self.loaded {
            return;
        }
        let same = |text: &str| stored.as_ref().is_some_and(|new| new.trim() == text.trim());
        if stored.is_some() && self.script_unsaved(cx) && !same(&self.typed_script(cx)) {
            self.page.saved = stored.clone().unwrap_or_default();
            self.loaded = stored;
            self.unsaved.touched();
            return;
        }
        let first = stored.is_some() && self.unsaved.first_fill(TypedText::Script);
        let kept = first
            .then(|| self.unsaved.kept(TypedText::Script).cloned())
            .flatten()
            .filter(|kept| !same(&kept.text));
        self.loaded = stored;
        self.edits_start_here();
        // Another text of the same video: undo goes on over it.
        self.show_script_text(!first && self.loaded.is_some(), window, cx);
        if let Some(kept) = kept {
            self.unsaved.set_over(TypedText::Script, kept.over);
            self.show_on_page(lined_script(&kept.text), window, cx);
        }
        self.unsaved.touched();
    }

    /// Whether the edits not saved were made on a script that another has
    /// replaced since.
    pub(super) fn edits_on_earlier(&self, cx: &App) -> bool {
        self.script_unsaved(cx)
            && self
                .loaded
                .as_ref()
                .zip(self.unsaved.over(TypedText::Script))
                .is_some_and(|(loaded, over)| loaded.trim() != over.trim())
    }

    /// Says that the page shows edits made on an earlier script, and shows
    /// the one saved to compare them with.
    pub(super) fn render_edits_on_earlier(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.edits_on_earlier(cx) {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let says = match self.unsaved.over(TypedText::Script) {
            // Typed before there was one.
            Some("") => Text::ScriptEditsBesideFirst,
            _ => Text::ScriptEditsOnEarlier,
        };
        let comparing = self.unsaved.comparing;
        let label = match comparing {
            true => Text::ScriptSavedHide,
            false => Text::ScriptSavedShow,
        };
        let saved = comparing.then(|| {
            let saved = self.loaded.as_deref().unwrap_or_default();
            let name = |text| div().text_caption().child(tr(bardo, text));
            v_flex()
                .w_full()
                .gap_2()
                .child(name(Text::ScriptSavedName))
                .child(
                    kit::well(cx)
                        .id("script-as-saved")
                        .debug_selector(|| "script-as-saved".into())
                        .max_h(kit::scaled(260.))
                        .scrolls_y()
                        .text_reading()
                        .child(SharedString::from(lined_script(saved).text)),
                )
                .child(name(Text::ScriptEditsName))
        });
        Some(
            v_flex()
                .w_full()
                .gap_2()
                .debug_selector(|| "edits-on-earlier".into())
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_3()
                        .items_center()
                        .child(
                            kit::said(Tone::Warning, says, bardo, cx)
                                .flex_1()
                                .min_w(kit::scaled(260.)),
                        )
                        .child(
                            div().debug_selector(|| "compare-script".into()).child(
                                kit::button(
                                    "compare-script",
                                    tr(bardo, label),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.unsaved.comparing = !this.unsaved.comparing;
                                        cx.notify();
                                    },
                                )),
                            ),
                        ),
                )
                .children(saved)
                .into_any_element(),
        )
    }
}

/// A text said whole in a notice, that scrolls when it is long.
fn quoted(field: TypedText, which: &str, text: &str, cx: &App) -> AnyElement {
    kit::well(cx)
        .id(SharedString::from(format!("{which}-{}", field.code())))
        .max_h(kit::scaled(160.))
        .scrolls_y()
        .text_body()
        .child(SharedString::from(text.to_owned()))
        .into_any_element()
}
