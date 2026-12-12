//! Personas screen: the library as a collection, the create/edit form with
//! the ElevenLabs voice picker and the generation presets as its inspector.
//! Personas are exported to and imported from package files through the
//! system's file dialogs; an imported persona whose voice is not (yet)
//! seen in the user's account shows a flag and how to fix it. Voices are
//! heard right here: the provider's stock preview from the picker, and a
//! sample read with the form's voice and presets below the presets. The
//! persona's look has its own section (`persona_look`) below the form.
//! Rules, storage and the voice listing live in `bardo_app`; this file maps
//! the form to a `PersonaDraft` and results back to the screen.

use crate::kit::Tipped as _;
use bardo_app::bardo_domain::{
    GenerationPresets, Persona, PersonaDetails, PersonaDraft, PersonaFieldError, PersonaId, Voice,
    VoiceCategory, VoiceFlag, VoiceRef,
};
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{LibraryItem, LibraryKind, ProjectId, Sharing};
use bardo_app::{
    Bardo, BudgetConsent, Control, Destination, LibraryUse, MainSave, PersonaError, SamplePlayer,
    SaveBlock, SpendEstimate, Text, TourAnchor, VoiceSample, VoiceSampleError, VoiceSampling,
    VoiceStatus, persona_package_folder,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, PathPromptOptions, ScrollHandle,
    SharedString, Subscription, Task, Window, div, px,
};
use std::collections::HashMap;

use crate::kit::{self, Tone};
use crate::library::{self, BringForm, LibraryScope, ShowGlobal};
use crate::parts::{Collection, CollectionKind, Header, Inspector, ScreenParts, Tile};
use crate::persona_look::LookSection;
use crate::sharing::{self, ImportPanel, SharingEvent, SharingPanel};
use crate::shell::tr;
use crate::spend::budget_question;
use crate::{guide, layout};

/// Field errors each control shows, and clears once the user edits it.
const NAME_ERRORS: &[PersonaFieldError] = &[
    PersonaFieldError::NameRequired,
    PersonaFieldError::NameTooLong,
];
const VOICE_ERRORS: &[PersonaFieldError] = &[PersonaFieldError::VoiceRequired];
const TONE_ERRORS: &[PersonaFieldError] = &[PersonaFieldError::ToneTooLong];
const SCRIPT_STYLE_ERRORS: &[PersonaFieldError] = &[PersonaFieldError::ScriptStyleTooLong];

/// One generation preset: its slider, labels and the error it can show.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Preset {
    Stability,
    Similarity,
    Style,
    Speed,
}

impl Preset {
    const ALL: [Preset; 4] = [
        Preset::Stability,
        Preset::Similarity,
        Preset::Style,
        Preset::Speed,
    ];

    fn label(self) -> Text {
        match self {
            Preset::Stability => Text::PresetStability,
            Preset::Similarity => Text::PresetSimilarity,
            Preset::Style => Text::PresetStyle,
            Preset::Speed => Text::PresetSpeed,
        }
    }

    fn hint(self) -> Text {
        match self {
            Preset::Stability => Text::PresetStabilityHint,
            Preset::Similarity => Text::PresetSimilarityHint,
            Preset::Style => Text::PresetStyleHint,
            Preset::Speed => Text::PresetSpeedHint,
        }
    }

    fn error(self) -> PersonaFieldError {
        match self {
            Preset::Stability => PersonaFieldError::StabilityOutOfRange,
            Preset::Similarity => PersonaFieldError::SimilarityOutOfRange,
            Preset::Style => PersonaFieldError::StyleOutOfRange,
            Preset::Speed => PersonaFieldError::SpeedOutOfRange,
        }
    }

    fn range(self) -> std::ops::RangeInclusive<u8> {
        match self {
            Preset::Speed => GenerationPresets::SPEED,
            _ => GenerationPresets::PERCENT,
        }
    }

    fn get(self, presets: &GenerationPresets) -> u8 {
        match self {
            Preset::Stability => presets.stability,
            Preset::Similarity => presets.similarity,
            Preset::Style => presets.style,
            Preset::Speed => presets.speed,
        }
    }

    fn set(self, presets: &mut GenerationPresets, value: u8) {
        match self {
            Preset::Stability => presets.stability = value,
            Preset::Similarity => presets.similarity = value,
            Preset::Style => presets.style = value,
            Preset::Speed => presets.speed = value,
        }
    }
}

/// The width of the preview button in the voice picker.
const PREVIEW_BUTTON: f32 = 20.;

/// How often a playing sample is checked for its end.
const SAMPLE_POLL: Duration = Duration::from_millis(150);

/// The sample the screen is making or playing.
#[derive(Clone, PartialEq, Eq)]
enum SampleKind {
    /// The provider's stock preview of a voice in the picker.
    Preview(VoiceRef),
    /// The sentence read with the form's voice and presets.
    Reading,
}

/// What the screen says about the last sample.
enum SampleNote {
    /// A stock preview of the named voice: free, deaf to the presets.
    Preview(String),
    /// Kept from before: no new call.
    Free,
    /// Read just now, billed this many characters.
    Billed(u64),
    Error(Text, Option<String>),
}

/// What the form footer says after the last action.
enum Notice {
    Saved,
    Duplicated(String),
    /// Where it went, and whether a photo of the user stayed behind.
    Exported(String, bool),
    Imported(String),
    /// Brought into the open project: the copy's name and the project's.
    Brought(String, String),
    Error(Text),
}

impl EventEmitter<ShowGlobal> for PersonasScreen {}

pub struct PersonasScreen {
    bardo: Entity<Bardo>,
    /// The open project's narrators, or the global library's.
    scope: LibraryScope,
    /// Whose narrators the list shows and new ones go to (`None`: the
    /// global library), read when the screen reloads.
    owner: Option<ProjectId>,
    /// A project scope with no project open.
    no_project: bool,
    /// *Bring into the project* in progress for the edited narrator.
    bring: Option<BringForm>,
    personas: Vec<Persona>,
    load_failed: bool,
    /// Scrolls the form, so a tour can bring its parts into view.
    form_scroll: ScrollHandle,
    /// The persona being edited; `None` while creating a new one.
    editing: Option<PersonaId>,
    /// Where the edited persona is used: channels and videos, by project.
    usage: Vec<LibraryUse>,
    name: Entity<InputState>,
    tone: Entity<TextareaState>,
    script_style: Entity<TextareaState>,
    voice: Option<VoiceRef>,
    /// Whether the voice is a clone or a realistic synthetic voice of a
    /// real person: exports then remind the user to disclose it.
    realistic_voice: bool,
    sliders: Vec<(Preset, Entity<SliderState>)>,
    picker_open: bool,
    /// The voice listing in flight; dropping it cancels the wait.
    listing: Option<Task<()>>,
    /// An export or import dialog that is open.
    dialog: Option<Task<()>>,
    picker_error: Option<Text>,
    /// Uses to confirm before the pending save goes through.
    confirm: Option<Vec<LibraryUse>>,
    field_errors: Vec<PersonaFieldError>,
    notice: Option<Notice>,
    /// The sentence a sample reads; blank reads the default one.
    sample_text: Entity<InputState>,
    /// The sample being made or played.
    sample: Option<SampleKind>,
    /// A sample being made; dropping it stops waiting for it.
    sampling: Option<Task<()>>,
    player: Option<SamplePlayer>,
    /// Watches the playing sample for its end.
    sample_watch: Option<Task<()>>,
    sample_note: Option<SampleNote>,
    /// A reading that would reach the budget, waiting for the user's
    /// answer.
    sample_ask: Option<SpendEstimate>,
    /// Whether the note is about a stock preview, so it shows in the
    /// voice picker rather than below the presets.
    note_in_picker: bool,
    /// The persona's look, below the form.
    look: Entity<LookSection>,
    /// The edited narrator's sharing, below the form.
    sharing: Entity<SharingPanel>,
    /// *Import from another project* and *Open item file…*.
    import: Entity<ImportPanel>,
    /// How the listed narrators take part in sharing, for their tags.
    shared: HashMap<LibraryItem, Sharing>,
    _subscriptions: Vec<Subscription>,
}

impl PersonasScreen {
    pub fn new(
        bardo: Entity<Bardo>,
        scope: LibraryScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let tone = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8));
        let script_style = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10));
        let sample_text = cx.new(|cx| InputState::new(window, cx));
        let look = cx.new(|cx| LookSection::new(bardo.clone(), window, cx));
        let defaults = GenerationPresets::default();
        let sliders: Vec<_> = Preset::ALL
            .into_iter()
            .map(|preset| {
                let range = preset.range();
                let slider = cx.new(|_| {
                    SliderState::new()
                        .min(f32::from(*range.start()))
                        .max(f32::from(*range.end()))
                        .step(1.)
                        .default_value(f32::from(preset.get(&defaults)))
                });
                (preset, slider)
            })
            .collect();

        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "persona-sharing"));
        let import =
            cx.new(|_| ImportPanel::new(bardo.clone(), "persona-import", LibraryKind::Narrator));
        let mut subscriptions = vec![
            cx.subscribe_in(&sharing, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe_in(&import, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe(&name, |this, _, event, cx| {
                this.edited(NAME_ERRORS, event, cx)
            }),
            cx.subscribe(&tone, |this, _, event, cx| {
                this.edited(TONE_ERRORS, event, cx)
            }),
            cx.subscribe(&script_style, |this, _, event, cx| {
                this.edited(SCRIPT_STYLE_ERRORS, event, cx)
            }),
            cx.subscribe(&sample_text, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.forget_sample_note(cx);
                }
            }),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
        ];
        for (preset, slider) in &sliders {
            let preset = *preset;
            subscriptions.push(cx.subscribe(slider, move |this, _, event, cx| {
                if let SliderEvent::Change(_) = event {
                    this.field_errors.retain(|error| *error != preset.error());
                    this.forget_sample_note(cx);
                    this.touched(cx);
                }
            }));
        }

        let mut screen = Self {
            bardo,
            scope,
            owner: None,
            no_project: false,
            bring: None,
            personas: Vec::new(),
            load_failed: false,
            form_scroll: ScrollHandle::new(),
            editing: None,
            usage: Vec::new(),
            realistic_voice: false,
            name,
            tone,
            script_style,
            voice: None,
            sliders,
            picker_open: false,
            listing: None,
            dialog: None,
            picker_error: None,
            confirm: None,
            field_errors: Vec::new(),
            notice: None,
            sample_text,
            sample: None,
            sampling: None,
            player: None,
            sample_watch: None,
            sample_note: None,
            sample_ask: None,
            note_in_picker: false,
            look,
            sharing,
            import,
            shared: HashMap::new(),
            _subscriptions: subscriptions,
        };
        screen.reload_list(cx);
        screen.relabel(window, cx);
        // Open on the first persona, so the screen shows a filled form.
        if let Some(first) = screen.personas.first().map(|p| p.id) {
            screen.edit(first, window, cx);
        }
        screen
    }

    /// Re-reads personas and the edited persona's channels; channels may
    /// have changed their default persona on the channels screen, and
    /// another project may be open.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.owner;
        self.reload_list(cx);
        let listed = self
            .editing
            .is_some_and(|id| self.personas.iter().any(|persona| persona.id == id));
        if self.owner != before || (self.editing.is_some() && !listed) {
            match self.personas.first().map(|persona| persona.id) {
                Some(first) => self.edit(first, window, cx),
                None => self.start_new(window, cx),
            }
        }
        self.reload_usage(cx);
        cx.notify();
    }

    /// A sharing change: the list re-reads, and shows an arrived item.
    fn shared_changed(&mut self, event: SharingEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SharingEvent::Changed => self.reload(window, cx),
            SharingEvent::Show(LibraryItem::Narrator(id)) => {
                self.reload_list(cx);
                self.edit(id, window, cx);
            }
            SharingEvent::Show(_) => self.reload(window, cx),
        }
    }

    fn reload_list(&mut self, cx: &mut Context<Self>) {
        let (owner, no_project) = self.scope.owner(self.bardo.read(cx));
        self.owner = owner;
        self.no_project = no_project;
        let project_scope = self.scope == LibraryScope::Project;
        self.import
            .update(cx, |import, cx| import.set_owner(owner, project_scope, cx));
        self.shared = sharing::sharing_map(self.bardo.read(cx), owner, LibraryKind::Narrator);
        self.sharing.update(cx, |sharing, cx| sharing.refresh(cx));
        if no_project {
            self.personas.clear();
            self.load_failed = false;
            return;
        }
        match self.bardo.read(cx).narrators(owner) {
            Ok(personas) => {
                self.personas = personas;
                self.load_failed = false;
            }
            Err(_) => self.load_failed = true,
        }
    }

    fn reload_usage(&mut self, cx: &mut Context<Self>) {
        self.usage = match self.editing {
            Some(id) => self.bardo.read(cx).persona_usage(id).unwrap_or_default(),
            None => Vec::new(),
        };
    }

    /// Any edit hides the "saved" notice, so it never describes unsaved
    /// edits, and drops a pending confirmation made for other values.
    fn touched(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.notice,
            Some(Notice::Saved | Notice::Duplicated(_) | Notice::Imported(_))
        ) {
            self.notice = None;
        }
        self.confirm = None;
        self.bring = None;
        cx.notify();
    }

    fn edited(&mut self, fields: &[PersonaFieldError], event: &InputEvent, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.field_errors.retain(|error| !fields.contains(error));
        self.touched(cx);
    }

    /// Placeholders follow the interface language.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let name = tr(bardo, Text::PersonaNamePlaceholder);
        let tone = tr(bardo, Text::PersonaTonePlaceholder);
        let style = tr(bardo, Text::PersonaScriptStylePlaceholder);
        let sentence = SharedString::from(bardo.sample_sentence());
        self.sample_text
            .update(cx, |input, cx| input.set_placeholder(sentence, window, cx));
        self.name
            .update(cx, |input, cx| input.set_placeholder(name, window, cx));
        self.tone
            .update(cx, |input, cx| input.set_placeholder(tone, window, cx));
        self.script_style
            .update(cx, |input, cx| input.set_placeholder(style, window, cx));
        cx.notify();
    }

    fn fill(&mut self, draft: &PersonaDraft, window: &mut Window, cx: &mut Context<Self>) {
        self.name.update(cx, |input, cx| {
            input.set_value(draft.name.clone(), window, cx)
        });
        self.tone.update(cx, |input, cx| {
            input.set_value(draft.tone.clone(), window, cx)
        });
        self.script_style.update(cx, |input, cx| {
            input.set_value(draft.script_style.clone(), window, cx)
        });
        for (preset, slider) in &self.sliders {
            let value = f32::from(preset.get(&draft.presets));
            slider.update(cx, |slider, cx| slider.set_value(value, window, cx));
        }
        self.voice = draft.voice.clone();
        self.realistic_voice = draft.realistic_voice;
        self.stop_sample(cx);
        self.sample_note = None;
        self.sample_ask = None;
    }

    fn presets(&self, cx: &App) -> GenerationPresets {
        let mut presets = GenerationPresets::default();
        for (preset, slider) in &self.sliders {
            let value = slider.read(cx).value().start().round().clamp(0., 255.) as u8;
            preset.set(&mut presets, value);
        }
        presets
    }

    fn draft(&self, cx: &App) -> PersonaDraft {
        PersonaDraft {
            name: self.name.read(cx).value().to_string(),
            voice: self.voice.clone(),
            tone: self.tone.read(cx).value().to_string(),
            script_style: self.script_style.read(cx).value().to_string(),
            presets: self.presets(cx),
            realistic_voice: self.realistic_voice,
        }
    }

    fn reset_feedback(&mut self) {
        self.field_errors.clear();
        self.notice = None;
        self.confirm = None;
        self.bring = None;
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.usage.clear();
        self.reset_feedback();
        self.fill(&PersonaDraft::default(), window, cx);
        self.look.update(cx, |look, cx| look.show(None, window, cx));
        self.sharing
            .update(cx, |sharing, cx| sharing.show(None, cx));
        cx.notify();
    }

    fn edit(&mut self, id: PersonaId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(persona) = self.personas.iter().find(|p| p.id == id) else {
            return;
        };
        let draft = PersonaDraft::from(&persona.details);
        let shown = (LibraryItem::Narrator(id), persona.details.name().to_owned());
        self.sharing
            .update(cx, |sharing, cx| sharing.show(Some(shown), cx));
        self.editing = Some(id);
        self.reset_feedback();
        self.fill(&draft, window, cx);
        self.reload_usage(cx);
        self.look
            .update(cx, |look, cx| look.show(Some(id), window, cx));
        cx.notify();
    }

    /// Saves the form. `confirmed` says the user saw where the persona is
    /// used; the first save of a used persona is not confirmed and gets
    /// the uses back to show.
    fn save(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.no_project && self.editing.is_none() {
            return;
        }
        let draft = self.draft(cx);
        let bardo = self.bardo.read(cx);
        let result = match self.editing {
            Some(id) => bardo.update_persona(id, draft, confirmed),
            None => bardo.create_persona_in(self.owner, draft),
        };
        match result {
            Ok(saved) => {
                self.reload_list(cx);
                self.editing = Some(saved.id);
                self.reset_feedback();
                // Show the normalized values (trimmed text).
                self.fill(&PersonaDraft::from(&saved.details), window, cx);
                self.reload_usage(cx);
                self.look
                    .update(cx, |look, cx| look.show(Some(saved.id), window, cx));
                self.notice = Some(Notice::Saved);
            }
            Err(PersonaError::InUse(uses)) => {
                self.field_errors.clear();
                self.notice = None;
                self.confirm = Some(uses);
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    fn confirm_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(true, window, cx);
    }

    /// Opens *Bring into the project* for the edited global narrator.
    fn start_bring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(persona) = self.edited_persona() else {
            return;
        };
        let name = persona.details.name().to_owned();
        self.confirm = None;
        self.notice = None;
        self.bring = Some(BringForm::new(&name, window, cx));
        cx.notify();
    }

    /// Copies the edited global narrator into the open project under the
    /// typed name; a taken name comes back with a suggestion in the field.
    fn bring_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(form)) = (self.editing, &self.bring) else {
            return;
        };
        let Some((project, project_name)) = library::open_project(self.bardo.read(cx)) else {
            return;
        };
        let name = form.typed(cx);
        // Edits not yet saved go to the copy, never to the global one.
        let draft = self.draft(cx);
        let edited = self.edited_persona().is_some_and(|persona| {
            PersonaDetails::validate(draft.clone()).ok().as_ref() != Some(&persona.details)
        });
        let bardo = self.bardo.read(cx);
        let result = bardo
            .bring_persona_into_project(id, project, Some(&name))
            .and_then(|copy| {
                if !edited {
                    return Ok(copy);
                }
                let draft = PersonaDraft {
                    name: copy.details.name().to_owned(),
                    ..draft
                };
                bardo.update_persona(copy.id, draft, true)
            });
        match result {
            Ok(copy) => {
                self.reload_list(cx);
                let shown = self.personas.iter().any(|persona| persona.id == copy.id);
                // Off the project's list, the form goes back to the global
                // narrator as saved: its edits went to the copy.
                self.edit(if shown { copy.id } else { id }, window, cx);
                self.bring = None;
                self.notice = Some(Notice::Brought(
                    copy.details.name().to_owned(),
                    project_name,
                ));
            }
            Err(PersonaError::NameClash { suggestion }) => {
                if let Some(form) = &mut self.bring {
                    form.error = Some(Text::LibraryNameClash);
                    form.name
                        .update(cx, |input, cx| input.set_value(suggestion, window, cx));
                }
            }
            Err(error) => {
                if let Some(form) = &mut self.bring {
                    form.error = error.form_message().or(Some(Text::PersonaNotSaved));
                }
            }
        }
        cx.notify();
    }

    /// The persona being edited, as listed.
    fn edited_persona(&self) -> Option<&Persona> {
        let id = self.editing?;
        self.personas.iter().find(|persona| persona.id == id)
    }

    /// Shows a narrator, as the Global library's tab does for one just
    /// created there from a project entry (#411).
    pub fn show(&mut self, id: PersonaId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.edit(id, window, cx);
    }

    /// With no project open, saves the new narrator the form holds in the
    /// global library instead, so nothing typed is lost, and asks for it
    /// on the Global library's tab (#411).
    fn create_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.no_project && self.editing.is_none()) {
            return;
        }
        let draft = self.draft(cx);
        match self.bardo.read(cx).create_persona_in(None, draft) {
            Ok(saved) => {
                self.start_new(window, cx);
                cx.emit(ShowGlobal(LibraryItem::Narrator(saved.id)));
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        // On a project's entry a global narrator's copy is the project's
        // own, so it shows in this list.
        match self.bardo.read(cx).duplicate_persona_into(id, self.owner) {
            Ok(copy) => {
                self.reload_list(cx);
                self.edit(copy.id, window, cx);
                self.notice = Some(Notice::Duplicated(copy.details.name().to_owned()));
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    /// Asks where to save the edited persona's package, then writes it.
    fn export(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        let name = match self.bardo.read(cx).persona_package_name(id) {
            Ok(name) => name,
            Err(error) => {
                self.show_error(&error);
                cx.notify();
                return;
            }
        };
        let chosen = cx.prompt_for_new_path(&persona_package_folder(), Some(&name));
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                match chosen {
                    Ok(Ok(Some(path))) => match this.bardo.read(cx).export_persona_to(id, &path) {
                        Ok(export) => {
                            this.notice = Some(Notice::Exported(
                                path.display().to_string(),
                                export.photo_left_out,
                            ));
                        }
                        Err(error) => this.show_error(&error),
                    },
                    // Cancelled.
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => this.notice = Some(Notice::Error(Text::FileDialogFailed)),
                }
                cx.notify();
            });
        }));
    }

    /// Asks for a package file, imports it and opens the new persona. Its
    /// voice is checked right away when no listing has been made yet.
    fn import(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::ImportPersonaDialog)),
        });
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.dialog = None;
                match chosen {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            this.import_from(path, window, cx);
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => this.notice = Some(Notice::Error(Text::FileDialogFailed)),
                }
                cx.notify();
            });
        }));
    }

    fn import_from(&mut self, path: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) {
        match self.bardo.read(cx).import_persona_from(self.owner, path) {
            Ok(imported) => {
                self.reload_list(cx);
                self.edit(imported.id, window, cx);
                self.notice = Some(Notice::Imported(imported.details.name().to_owned()));
                if imported.voice_flag == Some(VoiceFlag::Unchecked) && self.listing.is_none() {
                    self.load_voices(cx);
                }
            }
            Err(error) => self.show_error(&error),
        }
    }

    /// The stored flag of the persona being edited.
    fn edited_flag(&self) -> Option<VoiceFlag> {
        let id = self.editing?;
        self.personas.iter().find(|p| p.id == id)?.voice_flag
    }

    fn show_error(&mut self, error: &PersonaError) {
        self.field_errors = error.field_errors().to_vec();
        self.notice = error.form_message().map(Notice::Error);
        self.confirm = None;
    }

    fn toggle_picker(&mut self, cx: &mut Context<Self>) {
        self.picker_open = !self.picker_open;
        // A preview is controlled from the picker: it goes with it.
        if !self.picker_open && self.note_in_picker {
            self.stop_sample(cx);
            self.sample_note = None;
        }
        if self.picker_open && self.bardo.read(cx).voice_list().is_none() {
            self.load_voices(cx);
        }
        cx.notify();
    }

    /// Lists the account's voices on a background thread; the screen stays
    /// responsive and shows them when they arrive.
    fn load_voices(&mut self, cx: &mut Context<Self>) {
        let listing = match self.bardo.read(cx).voice_listing() {
            Ok(listing) => listing,
            Err(error) => {
                self.picker_error = error.form_message();
                cx.notify();
                return;
            }
        };
        let bardo = self.bardo.clone();
        let task = cx.spawn(async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { listing.run() })
                .await;
            bardo.update(cx, |bardo, cx| {
                bardo.record_voice_list(list);
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.listing = None;
                // The listing may have cleared or set voice flags.
                this.reload_list(cx);
                cx.notify();
            });
        });
        self.picker_error = None;
        self.listing = Some(task);
        cx.notify();
    }

    /// Picks a voice; one cloned from recordings is someone's real voice,
    /// so the disclosure flag turns on with it (the user can turn it off).
    fn pick(&mut self, voice: VoiceRef, category: VoiceCategory, cx: &mut Context<Self>) {
        let changed = self
            .voice
            .as_ref()
            .is_none_or(|current| !current.same_voice(&voice));
        if changed
            && matches!(
                category,
                VoiceCategory::Cloned | VoiceCategory::Professional
            )
        {
            self.realistic_voice = true;
        }
        self.voice = Some(voice);
        self.field_errors
            .retain(|error| !VOICE_ERRORS.contains(error));
        self.forget_sample_note(cx);
        self.touched(cx);
    }

    /// Plays the stock preview of a voice in the picker, or stops it when
    /// it is the one playing.
    fn toggle_preview(&mut self, voice: &Voice, cx: &mut Context<Self>) {
        let kind = SampleKind::Preview(voice.reference.clone());
        if self.sample.as_ref() == Some(&kind) {
            self.stop_sample(cx);
            return;
        }
        let prepared = self.bardo.read(cx).voice_preview(voice);
        self.start_sample(kind, prepared, cx);
    }

    /// Plays the sentence with the form's voice and presets, saved or
    /// not, or stops it when it is playing.
    fn toggle_reading(&mut self, cx: &mut Context<Self>) {
        if self.sample == Some(SampleKind::Reading) {
            self.stop_sample(cx);
            return;
        }
        self.read_sample(BudgetConsent::Ask, cx);
    }

    /// Reads the sentence; past the budget, asks first unless `consent`
    /// says the user already agreed.
    fn read_sample(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let text = self.sample_text.read(cx).value().to_string();
        let prepared =
            self.bardo
                .read(cx)
                .voice_sample(self.voice.as_ref(), self.presets(cx), &text, consent);
        if let Err(VoiceSampleError::OverBudget(estimate)) = prepared {
            self.stop_sample(cx);
            self.sample_note = None;
            self.sample_ask = Some(estimate);
            cx.notify();
            return;
        }
        self.start_sample(SampleKind::Reading, prepared, cx);
    }

    /// Makes the sample, on a background thread unless it is kept from
    /// before, then plays it. Any other sample stops first.
    fn start_sample(
        &mut self,
        kind: SampleKind,
        prepared: Result<VoiceSampling, bardo_app::VoiceSampleError>,
        cx: &mut Context<Self>,
    ) {
        self.stop_sample(cx);
        self.sample_ask = None;
        let sampling = match prepared {
            Ok(sampling) => sampling,
            Err(error) => {
                self.note_in_picker = matches!(kind, SampleKind::Preview(_));
                self.sample_note = Some(SampleNote::Error(
                    error.message(),
                    error.detail().map(str::to_owned),
                ));
                cx.notify();
                return;
            }
        };
        self.note_in_picker = matches!(kind, SampleKind::Preview(_));
        self.sample = Some(kind.clone());
        self.sample_note = None;
        if sampling.is_kept() {
            let sample = sampling.run();
            self.play_sample(sample, cx);
            return;
        }
        self.sampling = Some(cx.spawn(async move |this, cx| {
            let sample = cx
                .background_executor()
                .spawn(async move { sampling.run() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.sampling = None;
                // Stopped or replaced meanwhile: the sample stays kept for
                // next time, but does not play.
                if this.sample.as_ref() == Some(&kind) {
                    this.play_sample(sample, cx);
                }
            });
        }));
        cx.notify();
    }

    fn play_sample(&mut self, sample: VoiceSample, cx: &mut Context<Self>) {
        self.note_in_picker = matches!(
            sample.source,
            bardo_app::bardo_domain::SampleSource::Preview { .. }
        );
        let played = sample
            .result
            .and_then(|audio| Ok((self.bardo.read(cx).play_voice_sample(&audio)?, audio)));
        match played {
            Ok((player, audio)) => {
                self.sample_note = Some(match (&sample.source, audio.billed_characters) {
                    (bardo_app::bardo_domain::SampleSource::Preview { voice, .. }, _) => {
                        SampleNote::Preview(voice.name().to_owned())
                    }
                    (_, Some(characters)) => SampleNote::Billed(characters),
                    (_, None) => SampleNote::Free,
                });
                self.player = Some(player);
                self.sample_watch = Some(cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(SAMPLE_POLL).await;
                        let ended = this.update(cx, |this, cx| {
                            let ended = !this.player.as_ref().is_some_and(SamplePlayer::is_playing);
                            if ended {
                                this.player = None;
                                this.sample = None;
                                cx.notify();
                            }
                            ended
                        });
                        if ended.unwrap_or(true) {
                            break;
                        }
                    }
                }));
            }
            Err(error) => {
                self.sample = None;
                self.sample_note = Some(SampleNote::Error(
                    error.message(),
                    error.detail().map(str::to_owned),
                ));
            }
        }
        cx.notify();
    }

    /// Stops the sample being made or played.
    fn stop_sample(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = self.player.as_mut() {
            player.stop();
        }
        self.player = None;
        self.sample_watch = None;
        self.sampling = None;
        self.sample = None;
        cx.notify();
    }

    /// A changed voice, preset or sentence makes the note about the last
    /// sample (free or billed) and any budget question about it stale.
    fn forget_sample_note(&mut self, cx: &mut Context<Self>) {
        if self.sample_note.is_some() || self.sample_ask.is_some() {
            self.sample_note = None;
            self.sample_ask = None;
            cx.notify();
        }
    }

    /// Whether there are personas to show: the screen offers its tour
    /// only then.
    pub fn has_content(&self) -> bool {
        !self.load_failed && !self.personas.is_empty()
    }

    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "persona-list");
        let tiles: Vec<Tile> = self
            .personas
            .iter()
            .enumerate()
            .map(|(ix, persona)| {
                let id = persona.id;
                let mut tile = Tile::new(
                    ("persona", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.edit(id, window, cx)
                    })),
                );
                tile.selected = self.editing == Some(id);
                tile.title = Some(SharedString::from(persona.details.name().to_owned()));
                let voice = persona.details.voice().name();
                // Shown even when a flag takes the status: editing a global
                // narrator changes it everywhere.
                tile.text = Some(SharedString::from(
                    if self.scope == LibraryScope::Project && persona.is_global() {
                        format!(
                            "{voice} · {}",
                            tr(self.bardo.read(cx), Text::LibraryGlobalTag)
                        )
                    } else {
                        voice.to_owned()
                    },
                ));
                tile.status = persona
                    .voice_flag
                    .map(|flag| {
                        kit::chip(
                            Tone::Warning,
                            tr(self.bardo.read(cx), Text::VoiceFlagTag(flag)),
                            cx,
                        )
                        .into_any_element()
                    })
                    .or_else(|| {
                        (self.scope == LibraryScope::Project && persona.is_global())
                            .then(|| library::global_tag(self.bardo.read(cx), cx))
                    })
                    .or_else(|| {
                        let shared = self.shared.get(&LibraryItem::Narrator(id))?;
                        sharing::sharing_tag(self.bardo.read(cx), shared, cx)
                    });
                tile
            })
            .collect();
        let bardo = self.bardo.read(cx);
        collection.empty = Some(if self.load_failed {
            kit::notice(Tone::Danger, tr(bardo, Text::PersonasNotLoaded), cx).into_any_element()
        } else {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(
                    bardo,
                    if self.no_project {
                        Text::LibraryNoProject
                    } else {
                        Text::PersonasEmpty
                    },
                ))
                .into_any_element()
        });
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection
    }

    fn render_voice(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let loading = self.listing.is_some();

        let current: AnyElement =
            match &self.voice {
                Some(voice) => {
                    let status = match bardo.voice_status(voice) {
                        VoiceStatus::Available => Some((Text::VoiceAvailable, Tone::Success)),
                        VoiceStatus::Missing => Some((Text::VoiceMissing, Tone::Warning)),
                        VoiceStatus::Unknown => None,
                    };
                    v_flex()
                        .gap_0p5()
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_x_2()
                                .items_baseline()
                                .child(
                                    div()
                                        .font_semibold()
                                        .child(SharedString::from(voice.name().to_owned())),
                                )
                                .child(div().text_xs().text_color(theme.muted_foreground).child(
                                    SharedString::from(format!(
                                        "{} · {}",
                                        bardo.text(Text::ProviderName(voice.provider())),
                                        voice.id()
                                    )),
                                )),
                        )
                        .children(status.map(|(text, tone)| {
                            h_flex().child(kit::chip(tone, tr(bardo, text), cx))
                        }))
                        .into_any_element()
                }
                None => div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::PersonaVoiceNone))
                    .into_any_element(),
            };

        let toggle = if self.picker_open {
            Text::HideVoices
        } else {
            Text::ChooseVoice
        };
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("toggle-voices")
                    .small()
                    .outline()
                    .max_w_full()
                    .label(tr(bardo, toggle))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_picker(cx))),
            )
            .when(self.picker_open, |row| {
                row.child(
                    kit::button(
                        "reload-voices",
                        tr(bardo, Text::ReloadVoices),
                        kit::Rank::Quiet,
                    )
                    .loading(loading)
                    .disabled(loading)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.load_voices(cx))),
                )
            });

        let picker = self
            .picker_open
            .then(|| self.render_picker(cx).into_any_element());
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let error = self
            .field_errors
            .iter()
            .find(|e| VOICE_ERRORS.contains(e))
            .map(|error| {
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::PersonaFieldError(*error)))
            });

        let realistic = h_flex()
            .gap_1()
            .items_center()
            .child(
                kit::checkbox(
                    "persona-realistic-voice",
                    tr(bardo, Text::PersonaRealisticVoice),
                    self.realistic_voice,
                )
                .min_w_0()
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.realistic_voice = *checked;
                    this.touched(cx);
                })),
            )
            .child(guide::info(
                bardo,
                "persona-realistic-voice-info",
                tr(bardo, Text::PersonaRealisticVoiceHint),
                guide::refs::PERSONAS_REALISTIC,
            ));

        let scroll = Some(&self.form_scroll);
        v_flex()
            .gap_2()
            .child(kit::anchor_in(
                TourAnchor::Control(Control::PersonaVoice),
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .child(tr(bardo, Text::PersonaVoice)),
                            )
                            .child(guide::info(
                                bardo,
                                "persona-voice-info",
                                tr(bardo, Text::PersonaVoiceHint),
                                guide::refs::PERSONAS_VOICE,
                            )),
                    )
                    .child(current)
                    .child(buttons)
                    .children(picker)
                    .children(error),
                scroll,
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::PersonaRealistic),
                realistic,
                scroll,
            ))
            .into_any_element()
    }

    fn render_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = self
            .note_in_picker
            .then(|| self.render_sample_note(cx))
            .flatten();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let message = |text: SharedString, color| {
            div()
                .p_3()
                .text_sm()
                .text_color(color)
                .child(text)
                .into_any_element()
        };

        if let Some(error) = self.picker_error {
            return message(tr(bardo, error), theme.danger);
        }
        if self.listing.is_some() {
            return message(tr(bardo, Text::LoadingVoices), theme.muted_foreground);
        }
        let voices: &[Voice] = match bardo.voice_list().map(|list| &list.voices) {
            None => return message(tr(bardo, Text::LoadingVoices), theme.muted_foreground),
            Some(Err(failure)) => {
                return v_flex()
                    .p_3()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.danger)
                            .child(tr(bardo, Text::VoicesFailed)),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        SharedString::from(
                            bardo.text_with(Text::KeyCheckDetail, &[("detail", &failure.detail)]),
                        ),
                    ))
                    .into_any_element();
            }
            Some(Ok(voices)) if voices.is_empty() => {
                return message(tr(bardo, Text::VoicesEmpty), theme.muted_foreground);
            }
            Some(Ok(voices)) => voices,
        };

        let rows: Vec<AnyElement> =
            voices
                .iter()
                .enumerate()
                .map(|(ix, voice)| {
                    let selected = self
                        .voice
                        .as_ref()
                        .is_some_and(|current| current.same_voice(&voice.reference));
                    let mut traits = vec![
                        bardo
                            .text(Text::VoiceCategoryName(voice.category))
                            .into_owned(),
                    ];
                    traits.extend(voice.labels.iter().cloned());
                    let reference = voice.reference.clone();
                    let category = voice.category;
                    // Names line up whether or not a voice has a preview.
                    let preview = match voice.preview_url.is_some().then(|| {
                        let kind = SampleKind::Preview(voice.reference.clone());
                        let active = self.sample.as_ref() == Some(&kind);
                        let loading = active && self.sampling.is_some();
                        let (icon, tip) = if active {
                            (IconName::Pause, Text::VoicePreviewStop)
                        } else {
                            (IconName::Play, Text::VoicePreviewPlay)
                        };
                        let listed = voice.clone();
                        kit::icon_button(
                            ("voice-preview", ix),
                            icon,
                            tr(bardo, tip),
                            kit::Rank::Quiet,
                        )
                        .loading(loading)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                // The row behind picks the voice; this only plays.
                                cx.stop_propagation();
                                this.toggle_preview(&listed, cx)
                            },
                        ))
                    }) {
                        Some(button) => button.into_any_element(),
                        None => div().w(px(PREVIEW_BUTTON)).into_any_element(),
                    };
                    kit::list_row(("voice", ix), selected, cx)
                        .child(
                            h_flex()
                                .justify_between()
                                .gap_2()
                                .child(h_flex().gap_1().min_w_0().child(preview).child(
                                    div().font_semibold().child(SharedString::from(
                                        voice.reference.name().to_owned(),
                                    )),
                                ))
                                .when(selected, |row| {
                                    row.child(kit::chip_with(
                                        Tone::Success,
                                        IconName::Check,
                                        tr(bardo, Text::VoiceSelected),
                                        cx,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(SharedString::from(traits.join(" · "))),
                        )
                        .when(!voice.description.is_empty(), |row| {
                            row.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(SharedString::from(voice.description.clone())),
                            )
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.pick(reference.clone(), category, cx)
                        }))
                        .into_any_element()
                })
                .collect();

        kit::well(cx)
            .p_0()
            .child(
                div()
                    .px_3()
                    .pt_2()
                    .text_xs()
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::VoicesTitle)),
            )
            .children(note.map(|note| div().px_3().pt_1().child(note)))
            .child(
                v_flex()
                    .id("voice-list")
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .p_1()
                    .gap_0p5()
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_presets(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let rows: Vec<AnyElement> = self
            .sliders
            .iter()
            .map(|(preset, slider)| {
                let value = slider.read(cx).value().start().round();
                let error = self.field_errors.contains(&preset.error()).then(|| {
                    div()
                        .text_xs()
                        .text_color(theme.danger)
                        .child(tr(bardo, Text::PersonaFieldError(preset.error())))
                });
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(div().text_sm().child(tr(bardo, preset.label())))
                                    .child(guide::info(
                                        bardo,
                                        ("preset-info", *preset as usize),
                                        tr(bardo, preset.hint()),
                                        guide::refs::PERSONAS_PRESETS,
                                    )),
                            )
                            .child(div().text_sm().font_semibold().child(SharedString::from(
                                bardo.text_with(Text::PresetPercent, &[("n", &value.to_string())]),
                            ))),
                    )
                    .child(Slider::new(slider).horizontal())
                    .children(error)
                    .into_any_element()
            })
            .collect();

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .child(tr(bardo, Text::PersonaPresets)),
                    )
                    .child(guide::info(
                        bardo,
                        "persona-presets-info",
                        tr(bardo, Text::PersonaPresetsHint),
                        guide::refs::PERSONAS_PRESETS,
                    )),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .items_start()
                    .gap_x_6()
                    .gap_y_4()
                    .children(rows),
            )
            .child(self.render_sample(cx))
            .into_any_element()
    }

    /// What the last sample cost, or why it did not play.
    fn render_sample_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        self.sample_note.as_ref().map(|note| {
            let (color, text, detail): (_, SharedString, Option<&String>) = match note {
                SampleNote::Preview(voice) => (
                    theme.muted_foreground,
                    bardo
                        .text_with(Text::VoicePreviewNote, &[("voice", voice)])
                        .into(),
                    None,
                ),
                SampleNote::Free => (
                    theme.muted_foreground,
                    tr(bardo, Text::VoiceSampleFree),
                    None,
                ),
                SampleNote::Billed(characters) => (
                    theme.muted_foreground,
                    bardo
                        .text_with(Text::VoiceSampleBilled, &[("n", &characters.to_string())])
                        .into(),
                    None,
                ),
                SampleNote::Error(text, detail) => {
                    (theme.danger, tr(bardo, *text), detail.as_ref())
                }
            };
            v_flex()
                .gap_0p5()
                .child(div().text_xs().text_color(color).child(text))
                .children(detail.map(|detail| {
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(
                            bardo.text_with(Text::KeyCheckDetail, &[("detail", detail)]),
                        ))
                }))
                .into_any_element()
        })
    }

    /// The sentence read with the voice and presets as they are on the
    /// form, and what the last sample cost.
    fn render_sample(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = (!self.note_in_picker)
            .then(|| self.render_sample_note(cx))
            .flatten();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let reading = self.sample == Some(SampleKind::Reading);
        let loading = reading && self.sampling.is_some();
        let label = if reading && !loading {
            Text::VoiceSampleStop
        } else {
            Text::VoiceSamplePlay
        };
        let status = loading.then(|| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::VoiceSampleReading))
        });

        let ask = self.sample_ask.as_ref().map(|estimate| {
            budget_question(
                "voice-sample-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.read_sample(BudgetConsent::Confirmed, cx);
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sample_ask = None;
                    cx.notify();
                }),
            )
        });

        v_flex()
            .gap_2()
            .pt_1()
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .child(tr(bardo, Text::VoiceSampleTitle)),
                    )
                    .child(guide::info(
                        bardo,
                        "voice-sample-info",
                        tr(bardo, Text::VoiceSampleHint),
                        guide::refs::PERSONAS_SAMPLE,
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.sample_text)),
                    )
                    .child(
                        kit::button_with_icon(
                            "play-voice-sample",
                            if reading && !loading {
                                IconName::Pause
                            } else {
                                IconName::Play
                            },
                            tr(bardo, label),
                            kit::Rank::Secondary,
                        )
                        .loading(loading)
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_reading(cx)),
                        ),
                    ),
            )
            .children(status)
            .children(ask)
            .children(note)
            .into_any_element()
    }

    fn render_confirm(&self, uses: &[LibraryUse], cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let title = SharedString::from(
            bardo.text_with(Text::LibraryUsesTitle, &[("n", &uses.len().to_string())]),
        );
        let lines = uses.iter().map(library::use_line).collect();
        library::confirm_uses(
            "persona-save",
            &self.bardo,
            (title, lines),
            |this: &mut Self, window, cx| this.confirm_save(window, cx),
            |this: &mut Self, _, cx| {
                this.confirm = None;
                cx.notify();
            },
            cx,
        )
    }

    /// *Bring into the project* for the edited global narrator: the button,
    /// or its form once open. Only with a project open.
    fn render_bring(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let persona = self.edited_persona()?;
        if !persona.is_global() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let (_, project) = library::open_project(bardo)?;
        Some(match &self.bring {
            Some(form) => library::render_bring(
                "persona-bring",
                &self.bardo,
                (form, &project),
                |this: &mut Self, window, cx| this.bring_in(window, cx),
                |this: &mut Self, _, cx| {
                    this.bring = None;
                    cx.notify();
                },
                cx,
            ),
            None => library::bring_button(
                "bring-persona",
                &self.bardo,
                |this: &mut Self, window, cx| this.start_bring(window, cx),
                cx,
            ),
        })
    }

    /// Why the edited persona cannot narrate, and how to fix it.
    fn render_flag(&self, flag: VoiceFlag, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let loading = self.listing.is_some();
        kit::card(cx)
            .p_3()
            .gap_2()
            .border_color(theme.warning)
            .child(h_flex().child(kit::chip(
                Tone::Warning,
                tr(bardo, Text::VoiceFlagTag(flag)),
                cx,
            )))
            .child(
                div()
                    .text_sm()
                    .child(tr(bardo, Text::VoiceFlagExplanation(flag))),
            )
            .children(
                self.picker_error
                    .or_else(|| {
                        // The last check reached nothing to compare with.
                        matches!(bardo.voice_list().map(|list| &list.voices), Some(Err(_)))
                            .then_some(Text::VoicesFailed)
                    })
                    .filter(|_| !loading)
                    .map(|error| {
                        div()
                            .text_xs()
                            .text_color(theme.danger)
                            .child(tr(bardo, error))
                    }),
            )
            .child(
                h_flex().child(
                    kit::button(
                        "check-voices",
                        tr(bardo, Text::CheckVoices),
                        kit::Rank::Secondary,
                    )
                    .loading(loading)
                    .disabled(loading)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.load_voices(cx))),
                ),
            )
            .into_any_element()
    }

    fn render_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let flag = self.edited_flag().map(|flag| self.render_flag(flag, cx));
        let voice = self.render_voice(cx);
        let presets = self.render_presets(cx);
        let confirm = self
            .confirm
            .as_deref()
            .map(|uses| self.render_confirm(uses, cx));
        let bring = self.render_bring(cx);
        let linked = self.sharing.read(cx).is_linked();
        // With no project open, the main button creates in the global
        // library and the top of the form says so (#464).
        let main = MainSave::of(
            SaveBlock::of(
                self.no_project,
                self.editing.is_some(),
                linked,
                self.confirm.is_some(),
            ),
            true,
        );
        let block = main.blocked();
        let has_sharing = self.sharing.read(cx).has_content();
        let global_note = self
            .edited_persona()
            .filter(|persona| self.scope == LibraryScope::Project && persona.is_global())
            .map(|_| library::global_note(self.bardo.read(cx), cx));
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let scroll = Some(&self.form_scroll);
        let error_for = |fields: &[PersonaFieldError]| -> Option<AnyElement> {
            let error = self.field_errors.iter().find(|e| fields.contains(e))?;
            Some(
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::PersonaFieldError(*error)))
                    .into_any_element(),
            )
        };
        let field = |label: Text, control: AnyElement, below: Option<AnyElement>| {
            kit::field(tr(bardo, label), None, control, below)
        };

        let (title, action) = match self.editing {
            Some(_) => (Text::EditPersonaTitle, Text::SavePersona),
            None => (Text::NewPersonaTitle, Text::CreatePersona),
        };
        let usage = self.editing.map(|_| {
            let text: SharedString = if self.usage.is_empty() {
                tr(bardo, Text::PersonaUnused)
            } else {
                let places: Vec<String> = self.usage.iter().map(LibraryUse::line).collect();
                bardo
                    .text_with(Text::PersonaUsedBy, &[("places", &places.join("; "))])
                    .into()
            };
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        });
        // Shrinks and wraps beside the buttons; a copy's name can be long.
        let notice = self.notice.as_ref().map(|notice| {
            let (tone, text): (Tone, SharedString) = match notice {
                Notice::Saved => (Tone::Success, tr(bardo, Text::PersonaSaved)),
                Notice::Duplicated(name) => (
                    Tone::Success,
                    bardo
                        .text_with(Text::PersonaDuplicated, &[("name", name)])
                        .into(),
                ),
                Notice::Exported(path, photo_left_out) => (
                    Tone::Success,
                    bardo
                        .text_with(
                            if *photo_left_out {
                                Text::PersonaExportedNoLook
                            } else {
                                Text::PersonaExported
                            },
                            &[("path", path)],
                        )
                        .into(),
                ),
                Notice::Imported(name) => (
                    Tone::Success,
                    bardo
                        .text_with(Text::PersonaImported, &[("name", name)])
                        .into(),
                ),
                Notice::Brought(name, project) => (
                    Tone::Success,
                    bardo
                        .text_with(
                            Text::LibraryBrought,
                            &[("name", name), ("project", project)],
                        )
                        .into(),
                ),
                Notice::Error(text) => (Tone::Danger, tr(bardo, *text)),
            };
            kit::notice(tone, text, cx)
        });

        div().child(
            v_flex()
                .max_w(px(720.))
                .gap_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(kit::title(tr(bardo, title)))
                        .children(usage)
                        .children(global_note),
                )
                .children(library::main_save_notice(bardo, main, cx))
                .children(library::import_row(&self.import, bring, cx))
                .children(flag)
                .child(
                    kit::card(cx)
                        .p_4()
                        .gap_4()
                        .child(field(
                            Text::PersonaName,
                            Input::new(&self.name).into_any_element(),
                            error_for(NAME_ERRORS),
                        ))
                        .child(voice)
                        .child(kit::anchor_in(
                            TourAnchor::Control(Control::PersonaStyle),
                            v_flex()
                                .gap_4()
                                .child(field(
                                    Text::PersonaTone,
                                    kit::text_area(&self.tone).into_any_element(),
                                    error_for(TONE_ERRORS),
                                ))
                                .child(field(
                                    Text::PersonaScriptStyle,
                                    kit::text_area(&self.script_style).into_any_element(),
                                    error_for(SCRIPT_STYLE_ERRORS),
                                )),
                            scroll,
                        ))
                        .child(kit::anchor_in(
                            TourAnchor::Control(Control::PersonaPresets),
                            presets,
                            scroll,
                        )),
                )
                .child(kit::anchor_in(
                    TourAnchor::Control(Control::PersonaLook),
                    self.look.clone(),
                    scroll,
                ))
                .children(confirm)
                .when(has_sharing, |form| {
                    form.child(kit::anchor_in(
                        TourAnchor::Control(Control::LibrarySharing),
                        self.sharing.clone(),
                        scroll,
                    ))
                })
                .child(kit::anchor_in(
                    TourAnchor::Control(Control::PersonaShare),
                    h_flex()
                        .flex_wrap()
                        .gap_3()
                        .child(
                            kit::button(
                                "save-persona",
                                tr(bardo, main.label(action)),
                                kit::lead_if(
                                    !(self.confirm.is_some() || block.is_some()),
                                    kit::Lead::Decision,
                                ),
                            )
                            .disabled(self.confirm.is_some() || block.is_some())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                if main == MainSave::CreateGlobal {
                                    this.create_global(window, cx);
                                } else {
                                    this.save(false, window, cx);
                                }
                            }))
                            .tip_if(
                                gpui_kit::ElementId::from("save-persona"),
                                block.map(|block| tr(bardo, block.reason())),
                            ),
                        )
                        .when(self.editing.is_some(), |row| {
                            row.child(
                                kit::button(
                                    "duplicate-persona",
                                    tr(bardo, Text::DuplicatePersona),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| this.duplicate(window, cx),
                                )),
                            )
                            .child(
                                kit::button(
                                    "export-persona",
                                    tr(bardo, Text::ExportPersona),
                                    kit::Rank::Secondary,
                                )
                                .disabled(self.dialog.is_some())
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.export(cx)),
                                ),
                            )
                            .child(guide::info(
                                bardo,
                                "persona-export-info",
                                tr(bardo, Text::PersonaExportHint),
                                guide::refs::PERSONAS_SHARE,
                            ))
                        })
                        .children(notice.map(|notice| notice.flex_1()))
                        .children(block.map(|block| {
                            div()
                                .w_full()
                                .child(library::save_block_note(bardo, block, cx))
                        })),
                    scroll,
                )),
        )
    }
}

impl Render for PersonasScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collection = self.collection(cx);
        let form = self.render_form(cx).into_any_element();
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Narrators, cx);
        let info = guide::info(
            bardo,
            "personas-info",
            tr(bardo, Text::PersonasHint),
            guide::refs::PERSONAS_LIBRARY,
        )
        .into_any_element();
        header.info = guide::header_info(
            bardo,
            Destination::Narrators,
            self.has_content(),
            Some(info),
            cx,
        );
        header.actions = vec![
            kit::button(
                "import-persona",
                tr(bardo, Text::ImportPersona),
                kit::Rank::Secondary,
            )
            .disabled(self.dialog.is_some() || self.no_project)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import(cx)))
            .into_any_element(),
            kit::button(
                "new-persona",
                tr(bardo, Text::NewPersona),
                kit::Lead::Create,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.start_new(window, cx)))
            .into_any_element(),
        ];
        let mut parts = ScreenParts::new(header);
        // The month's budgets past 80%, once for the screen (#462).
        parts.notices.extend(crate::spend::budget_notice(bardo, cx));
        parts.collection = Some(collection);
        parts.inspector = Some(Inspector::new(vec![form]));
        parts.scroll = Some(self.form_scroll.clone());
        layout::screen(parts, cx)
    }
}
