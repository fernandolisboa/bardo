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

use crate::empties;
use crate::icons;
use crate::kit::Scrolls as _;
use crate::kit::{As, Spoken as _, TextRoles as _};
use crate::leaving::{self, Leaving, RecordForm};
use bardo_app::bardo_domain::{
    GenerationPresets, Persona, PersonaDetails, PersonaDraft, PersonaFieldError, PersonaId,
    Provider, ThemeFamily, Voice, VoiceCategory, VoiceFlag, VoiceRef,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{LibraryItem, LibraryKind, ProjectId, Sharing};
use bardo_app::{
    Bardo, BudgetConsent, Control, Destination, LibraryUse, MainSave, PersonaError, SamplePlayer,
    SaveBar, SaveBlock, SpendEstimate, Text, TourAnchor, VoiceSample, VoiceSampleError,
    VoiceSampling, VoiceStatus, persona_package_folder, voice_provider_name,
};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, PathPromptOptions,
    ScrollHandle, SharedString, Subscription, Task, Window, div,
};
use std::collections::HashMap;

use crate::appearance::look;
use crate::kit::{self, Tone};
use crate::library::{self, Began, BringForm, LibraryScope, ShowGlobal};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, FieldHint, Form, FormField, FormGroup,
    FormHeading, Header, Inspector, More, MoreItem, ScreenParts, Tile,
};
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

/// The room of a preset's value beside its slider, in px at 100%: the
/// longest one, 120%, in every style and theme.
const PRESET_VALUE: f32 = 44.;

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
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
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
    /// *Choose voice* takes the keyboard as it draws: the voice is what is
    /// missing.
    to_voices: Rc<Cell<bool>>,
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
    /// The form as it was last filled: *Save* leads while it differs.
    pristine: PersonaDraft,
    _subscriptions: Vec<Subscription>,
}

impl PersonasScreen {
    /// *Save anyway*, to the question about where it is used.
    #[cfg(test)]
    pub(crate) fn accept_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_save(window, cx);
    }

    /// The description of the look.
    #[cfg(test)]
    pub(crate) fn look_for_tests(&self, cx: &App) -> Entity<TextareaState> {
        self.look.read(cx).description_for_tests()
    }

    /// Two fields of the form.
    #[cfg(test)]
    pub(crate) fn fields_for_tests(&self) -> (Entity<InputState>, Entity<TextareaState>) {
        (self.name.clone(), self.tone.clone())
    }

    #[cfg(test)]
    pub(crate) fn scroll_for_tests(&self) -> ScrollHandle {
        self.form_scroll.clone()
    }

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

        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "persona-sharing").in_menu());
        let import = cx.new(|_| {
            ImportPanel::new(bardo.clone(), "persona-import", LibraryKind::Narrator).in_menu()
        });
        let mut subscriptions = vec![
            cx.subscribe_in(&sharing, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe_in(&import, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe(&look, |this, _, _: &Began, cx| this.quiet(cx)),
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
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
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
            to_voices: Rc::default(),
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
            pristine: PersonaDraft::default(),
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
        // A new one typed with no project open is about none of them: it
        // stays when a first project opens by itself.
        let typed = self.no_project && self.editing.is_none() && self.unsaved(cx);
        self.reload_list(cx);
        let listed = self
            .editing
            .is_some_and(|id| self.personas.iter().any(|persona| persona.id == id));
        if (self.owner != before && !typed) || (self.editing.is_some() && !listed) {
            match self.personas.first().map(|persona| persona.id) {
                Some(first) => self.edit(first, window, cx),
                None => self.start_new(window, cx),
            }
        } else if let Some(id) = self.editing {
            // It may have been changed in the project or in the global
            // library, where the same narrator has a form too.
            if let Some(stored) = self.stored(cx) {
                if stored != self.pristine && !self.changed(cx) {
                    self.edit(id, window, cx);
                } else {
                    self.catch_up(stored, window, cx);
                }
            }
            self.look
                .update(cx, |look, cx| look.show(Some(id), window, cx));
        }
        self.reload_usage(cx);
        // A key saved or taken out meanwhile forgets the voices listed
        // before it, and an open list would wait for them for ever.
        if self.picker_open && self.listing.is_none() && self.bardo.read(cx).voice_list().is_none()
        {
            self.load_voices(cx);
        }
        cx.notify();
    }

    /// The narrator on the form as it is stored now.
    fn stored(&self, cx: &App) -> Option<PersonaDraft> {
        let id = self.editing?;
        let all = self.bardo.read(cx).narrators(self.owner).ok()?;
        let persona = all.iter().find(|persona| persona.id == id)?;
        Some(PersonaDraft::from(&persona.details))
    }

    /// Takes in what changed elsewhere since the form was filled, under what
    /// was typed here: a save writes the whole form.
    fn catch_up(&mut self, stored: PersonaDraft, window: &mut Window, cx: &mut Context<Self>) {
        if stored == self.pristine {
            return;
        }
        let draft = self.draft(cx).typed_over(&self.pristine, &stored);
        self.reset_feedback();
        self.fill(&draft, window, cx);
        self.pristine = stored;
        let shown = self.editing.zip(self.edited_persona()).map(|(id, it)| {
            let name = it.details.name().to_owned();
            (LibraryItem::Narrator(id), name)
        });
        self.sharing
            .update(cx, |sharing, cx| sharing.show(shown, cx));
    }

    /// What the last action said goes, wherever it stands: another begins
    /// (#1078).
    fn quiet(&mut self, cx: &mut Context<Self>) {
        self.unsay();
        sharing::hush(&self.sharing, &self.import, cx);
    }

    /// What the screen itself last said goes.
    fn unsay(&mut self) {
        self.notice = None;
    }

    /// A sharing change: the list re-reads, and shows an arrived item.
    fn shared_changed(&mut self, event: SharingEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SharingEvent::Acted(panel) => {
                self.unsay();
                sharing::hush_other(panel, &self.sharing, &self.import, cx);
                cx.notify();
            }
            SharingEvent::Changed => {
                self.reload(window, cx);
                sharing::heard(&self.sharing, cx);
            }
            SharingEvent::Show(LibraryItem::Narrator(id)) => {
                self.reload_list(cx);
                let name = self.named(id);
                let import = self.import.clone();
                sharing::open_brought(self, id, name, &import, window, cx);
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
        if !matches!(self.notice, Some(Notice::Error(_)) | None) {
            self.notice = None;
        }
        sharing::hush_done(&self.sharing, &self.import, cx);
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
        self.pristine = self.draft(cx);
    }

    /// Whether the form differs from what it was last filled with.
    fn changed(&self, cx: &App) -> bool {
        self.draft(cx) != self.pristine
    }

    /// What the first required field left empty says; *Save* is off while
    /// there is one.
    fn missing(&self, cx: &App) -> Option<Text> {
        let errors = PersonaDetails::validate(self.draft(cx)).err()?;
        errors
            .into_iter()
            .find(|error| {
                matches!(
                    error,
                    PersonaFieldError::NameRequired | PersonaFieldError::VoiceRequired
                )
            })
            .map(Text::PersonaFieldError)
    }

    /// What the main button does now, or why it cannot.
    fn main_save(&self, cx: &App) -> MainSave {
        let linked = self.sharing.read(cx).is_linked();
        let asks = self.confirm.is_some();
        MainSave::of(
            SaveBlock::of(self.no_project, self.editing.is_some(), linked, asks),
            true,
        )
    }

    /// What *Save* can do now.
    fn bar(&self, cx: &App) -> SaveBar {
        let bar = SaveBar::of(self.main_save(cx), self.missing(cx), self.changed(cx));
        bar.asking(self.confirm.is_some() || self.leaving.asks())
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

    /// The form of a new narrator, its name ready to type: what the header's
    /// *New* opens.
    fn begin_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
        self.name.update(cx, |name, cx| name.focus(window, cx));
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.form_scroll.set_offset(Default::default());
        self.usage.clear();
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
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
        if self.editing.replace(id) != Some(id) {
            self.form_scroll.set_offset(Default::default());
        }
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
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
        self.quiet(cx);
        if !confirmed {
            self.leaving.forget();
        }
        if self.no_project && self.editing.is_none() {
            return;
        }
        if let Some(stored) = self.stored(cx) {
            self.catch_up(stored, window, cx);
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
                kit::show_question();
            }
            Err(error) => {
                self.show_error(&error);
                leaving::refused(self, window, cx);
            }
        }
        cx.notify();
    }

    fn confirm_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(true, window, cx);
        leaving::saved(self, window, cx);
    }

    /// Opens *Bring into the project* for the edited global narrator.
    fn start_bring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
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

    /// Opens `id` from elsewhere than its row, asking first where that
    /// would drop what was typed in another.
    fn come_to(&mut self, id: PersonaId, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.named(id);
        leaving::open(self, id, name, window, cx);
    }

    /// The name the list shows `id` under.
    fn named(&self, id: PersonaId) -> SharedString {
        (self.personas.iter().find(|it| it.id == id))
            .map(|it| SharedString::from(it.details.name().to_owned()))
            .unwrap_or_default()
    }

    /// Shows a narrator, as the Global library's tab does for one just
    /// created there from a project entry (#411).
    pub fn show(&mut self, id: PersonaId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.come_to(id, window, cx);
    }

    /// [`Self::show`] for one this screen lists: one of another project
    /// is not edited here.
    pub fn show_listed(&mut self, id: PersonaId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        let listed = self.personas.iter().any(|persona| persona.id == id);
        if self.editing != Some(id) && listed {
            self.come_to(id, window, cx);
        }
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
        self.quiet(cx);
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
        self.quiet(cx);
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
        self.quiet(cx);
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
        let keys = bardo.read(cx).voice_keys();
        let task = cx.spawn(async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { listing.run() })
                .await;
            let current = bardo.update(cx, |bardo, cx| {
                let current = bardo.voice_keys() == keys;
                if current {
                    bardo.record_voice_list(list);
                    cx.notify();
                }
                current
            });
            let _ = this.update(cx, |this, cx| {
                this.listing = None;
                if !current {
                    // A key was saved or taken out meanwhile.
                    return this.load_voices(cx);
                }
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
                let named = SharedString::from(persona.details.name().to_owned());
                let mut tile = Tile::new(
                    ("persona", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, id, named.clone(), window, cx)
                    })),
                );
                tile.selected = self.editing == Some(id);
                tile.title = Some(SharedString::from(persona.details.name().to_owned()));
                let voice = persona.details.voice().name();
                // A flag takes the chip's place: the words say it then, as
                // editing a global narrator changes it everywhere.
                let global = self.scope == LibraryScope::Project && persona.is_global();
                tile.text = Some(SharedString::from(
                    if global && persona.voice_flag.is_some() {
                        library::with_global(self.bardo.read(cx), voice)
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
                    .or_else(|| global.then(|| library::global_tag(self.bardo.read(cx), cx)))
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
            let empty = if self.no_project {
                empties::no_project(bardo, Destination::Narrators, Text::LibraryNoProject)
            } else {
                EmptyState::new(
                    icons::destination(Destination::Narrators),
                    tr(bardo, Text::PersonasEmpty),
                )
                .why(tr(bardo, Text::PersonasEmptyWhy))
            };
            kit::empty_state(empty, cx).into_any_element()
        });
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// The voice field's control (the voice, the picker's buttons, the
    /// picker) and the *realistic voice* line with its info mark, which
    /// stays: it is a network's rule.
    fn render_voice(&self, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let linked = self.sharing.read(cx).is_linked();
        let loading = self.listing.is_some();
        let picking = self.picker_open && !linked;

        let current: AnyElement = match &self.voice {
            Some(voice) => {
                let status = match bardo.voice_status(voice) {
                    VoiceStatus::Available => Some((Text::VoiceAvailable, Tone::Success)),
                    VoiceStatus::Missing => Some((Text::VoiceMissing, Tone::Warning)),
                    VoiceStatus::Unknown => None,
                };
                v_flex()
                    .gap(kit::scaled(2.))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_x_2()
                            .items_baseline()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_body()
                                    .font_semibold()
                                    .child(SharedString::from(voice.name().to_owned())),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .text_caption()
                                    .text_color(theme.muted_foreground)
                                    .child(SharedString::from(format!(
                                        "{} · {}",
                                        bardo.text(Text::ProviderName(voice.provider())),
                                        voice.id()
                                    ))),
                            ),
                    )
                    .children(status.map(|(text, tone)| {
                        // What is wrong is a sentence or two, more than
                        // a mark holds.
                        match tone {
                            Tone::Warning => {
                                kit::notice(tone, tr(bardo, text), cx).into_any_element()
                            }
                            _ => h_flex()
                                .child(kit::chip(tone, tr(bardo, text), cx))
                                .into_any_element(),
                        }
                    }))
                    .into_any_element()
            }
            None => div()
                .text_body()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::PersonaVoiceNone))
                .into_any_element(),
        };

        let toggle = if picking {
            Text::HideVoices
        } else {
            Text::ChooseVoice
        };
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                kit::button("toggle-voices", tr(bardo, toggle), kit::Rank::Secondary)
                    .disabled(linked)
                    .taking_focus(&self.to_voices)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_picker(cx))),
            )
            .when(picking, |row| {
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

        let picker = picking.then(|| self.render_picker(cx).into_any_element());
        let bardo = self.bardo.read(cx);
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
                .disabled(linked)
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

        (
            v_flex()
                .gap_2()
                .child(current)
                .child(buttons)
                .children(picker)
                .into_any_element(),
            realistic.into_any_element(),
        )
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
                .text_body()
                .text_color(color)
                .child(text)
                .into_any_element()
        };

        if let Some(error) = self.picker_error {
            return div()
                .p_3()
                .child(kit::field_refusal(error, bardo, cx))
                .into_any_element();
        }
        if self.listing.is_some() {
            return message(tr(bardo, Text::LoadingVoices), theme.muted_foreground);
        }
        let Some(list) = bardo.voice_list() else {
            return message(tr(bardo, Text::LoadingVoices), theme.muted_foreground);
        };

        // A heading per provider, then its voices or why there are none;
        // the index runs on across groups so every row keeps its own id.
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut ix = 0usize;
        for group in &list.groups {
            rows.push(
                div()
                    .px_2()
                    .pt_2()
                    .text_caption()
                    .font_semibold()
                    .child(SharedString::from(voice_provider_name(group.provider)))
                    .into_any_element(),
            );
            let voices: &[Voice] = match &group.voices {
                Err(failure) => {
                    rows.push(
                        v_flex()
                            .px_2()
                            .pb_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_body()
                                    .text_color(theme.danger)
                                    .child(tr(bardo, Text::VoicesFailed)),
                            )
                            .child(
                                div()
                                    .text_caption()
                                    .text_color(theme.muted_foreground)
                                    .child(SharedString::from(bardo.text_with(
                                        Text::KeyCheckDetail,
                                        &[("detail", &failure.detail)],
                                    ))),
                            )
                            .into_any_element(),
                    );
                    continue;
                }
                Ok(voices) if voices.is_empty() => {
                    rows.push(
                        div()
                            .px_2()
                            .pb_1()
                            .text_body()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::VoicesEmpty))
                            .into_any_element(),
                    );
                    continue;
                }
                Ok(voices) => voices,
            };
            let first = ix;
            ix += voices.len();
            rows.extend(self.voice_rows(voices, first, cx));
        }

        kit::well(cx)
            .p_0()
            .child(
                div()
                    .px_3()
                    .pt_2()
                    .text_caption()
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::VoicesTitle)),
            )
            .children(note.map(|note| div().px_3().pt_1().child(note)))
            .child(
                v_flex()
                    .id("voice-list")
                    .max_h(kit::scaled(280.))
                    .scrolls_y()
                    .p_1()
                    .gap(kit::scaled(2.))
                    .children(rows),
            )
            .into_any_element()
    }

    /// The rows of one provider's voices; `first` numbers them on from
    /// the groups above.
    fn voice_rows(&self, voices: &[Voice], first: usize, cx: &Context<Self>) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        voices
            .iter()
            .enumerate()
            .map(|(at, voice)| {
                let ix = first + at;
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
                    None => div()
                        .w(crate::appearance::tokens().control)
                        .into_any_element(),
                };
                kit::list_row(("voice", ix), selected, cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex().gap_1().min_w_0().child(preview).child(
                                    div().text_body().font_semibold().child(SharedString::from(
                                        voice.reference.name().to_owned(),
                                    )),
                                ),
                            )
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
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(traits.join(" · "))),
                    )
                    .when(!voice.description.is_empty(), |row| {
                        row.child(
                            div()
                                .text_caption()
                                .text_color(theme.muted_foreground)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(SharedString::from(voice.description.clone())),
                        )
                    })
                    .on_press(
                        As::Row { chosen: selected },
                        voice.reference.name().to_owned(),
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.pick(reference.clone(), category, cx)
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Whether the form's voice is read by Eleven v4, which has no style or
    /// speed setting (#732).
    fn on_v4(&self, bardo: &Bardo) -> bool {
        !bardo.ai_choice().narration.takes_style_and_speed()
            && self
                .voice
                .as_ref()
                .is_some_and(|voice| voice.provider() == Provider::ElevenLabs)
    }

    /// The presets as fields, a slider each with its value beside it and
    /// what it does under it, then the sample that reads with them.
    fn preset_fields(&self, cx: &mut Context<Self>) -> Vec<FormField> {
        let sample = self.render_sample(cx);
        let linked = self.sharing.read(cx).is_linked();
        let bardo = self.bardo.read(cx);
        let on_v4 = self.on_v4(bardo);
        // A preset without effect is drawn muted; in high contrast at full
        // strength, so its bar can still be seen.
        let muted = cx.theme().muted_foreground;
        let high_contrast = look(cx).theme.family() == ThemeFamily::HighContrast;
        let muted_bar = muted.opacity(if high_contrast { 1. } else { 0.5 });
        let mut fields: Vec<FormField> =
            self.sliders
                .iter()
                .map(|(preset, slider)| {
                    let value = slider.read(cx).value().start().round();
                    let unheard = on_v4 && matches!(preset, Preset::Style | Preset::Speed);
                    let off = linked || unheard;
                    FormField::new(
                        tr(bardo, preset.label()),
                        h_flex()
                            .gap_3()
                            .items_center()
                            .child(
                                div().flex_1().min_w_0().child(kit::called(
                                    ("preset", slider.entity_id()),
                                    tr(bardo, preset.label()),
                                    Slider::new(slider)
                                        .horizontal()
                                        .disabled(off)
                                        .when(off, |slider| slider.bg(muted_bar)),
                                )),
                            )
                            .child(
                                // As wide for 5% as for 120%, so the
                                // sliders end at one place (#867).
                                div()
                                    .flex_none()
                                    .w(kit::scaled(PRESET_VALUE))
                                    .text_right()
                                    .text_body()
                                    .font_semibold()
                                    .when(off, |value| value.text_color(muted))
                                    .child(SharedString::from(bardo.text_with(
                                        Text::PresetPercent,
                                        &[("n", &value.to_string())],
                                    ))),
                            ),
                    )
                    .error(
                        self.field_errors
                            .contains(&preset.error())
                            .then(|| tr(bardo, Text::PersonaFieldError(preset.error()))),
                    )
                    .hint(FieldHint::always(tr(
                        bardo,
                        if off {
                            Text::PresetNotOnV4
                        } else {
                            preset.hint()
                        },
                    )))
                })
                .collect();
        // What a sample costs stays behind its info mark.
        fields.push(
            FormField::new(tr(bardo, Text::VoiceSampleTitle), sample)
                .info(guide::info(
                    bardo,
                    "voice-sample-info",
                    tr(bardo, Text::VoiceSampleHint),
                    guide::refs::PERSONAS_SAMPLE,
                ))
                .wide(),
        );
        fields
    }

    /// What the last sample cost, or why it did not play.
    fn render_sample_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        self.sample_note.as_ref().map(|note| {
            let (color, text, detail): (_, SharedString, Option<&String>) = match note {
                SampleNote::Error(text, None) => {
                    return kit::field_refusal(*text, bardo, cx).into_any_element();
                }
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
                    (theme.danger, kit::words(*text, bardo), detail.as_ref())
                }
            };
            v_flex()
                .gap(kit::scaled(2.))
                .child(div().text_caption().text_color(color).child(text))
                .children(match note {
                    SampleNote::Error(text, _) => kit::ways_out(*text, bardo),
                    _ => None,
                })
                .children(detail.map(|detail| {
                    div()
                        .text_caption()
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
                .text_caption()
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
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(kit::input(&self.sample_text)),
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

    /// Whether *Bring into the project* is offered: the edited narrator
    /// is a global one and a project is open.
    fn can_bring(&self, cx: &App) -> bool {
        self.edited_persona().is_some_and(Persona::is_global)
            && library::open_project(self.bardo.read(cx)).is_some()
    }

    /// The *Bring into the project* form, once the item's menu opened it.
    fn render_bring(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.bring.as_ref()?;
        let (_, project) = library::open_project(self.bardo.read(cx))?;
        Some(library::render_bring(
            "persona-bring",
            &self.bardo,
            (form, &project),
            |this: &mut Self, window, cx| this.bring_in(window, cx),
            |this: &mut Self, _, cx| {
                this.bring = None;
                cx.notify();
            },
            cx,
        ))
    }

    /// The item's own actions, in its *more* menu (#402): the imports,
    /// *Bring into the project*, *Duplicate*, *Export*, then what the
    /// sharing panel offers.
    fn more(&self, cx: &mut Context<Self>) -> More {
        let screen = cx.entity().downgrade();
        let run = |action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let screen = screen.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = screen.update(cx, |this, cx| action(this, window, cx));
            }
        };
        let bardo = self.bardo.read(cx);
        let mut items = ImportPanel::menu(&self.import, cx);
        items.push(
            MoreItem::new(
                tr(bardo, Text::ImportPersona),
                None,
                run(|this, _, cx| {
                    // One file dialog at a time.
                    if this.dialog.is_none() {
                        this.import(cx);
                    }
                }),
            )
            .disabled(self.no_project.then(|| tr(bardo, Text::LibraryNoProject))),
        );
        if self.can_bring(cx) && self.bring.is_none() {
            items.push(MoreItem::new(
                tr(bardo, Text::LibraryBring),
                IconName::Plus,
                run(Self::start_bring),
            ));
        }
        if self.editing.is_some() {
            items.push(
                MoreItem::new(
                    tr(bardo, Text::DuplicatePersona),
                    None,
                    run(Self::duplicate),
                )
                .separated(),
            );
            items.push(MoreItem::new(
                tr(bardo, Text::ExportPersona),
                None,
                run(|this, _, cx| {
                    if this.dialog.is_none() {
                        this.export(cx);
                    }
                }),
            ));
        }
        let mut shared = SharingPanel::menu(&self.sharing, cx).into_iter();
        if let Some(first) = shared.next() {
            items.push(first.separated());
            items.extend(shared);
        }
        More {
            back: None,
            id: "persona-more".into(),
            name: tr(bardo, Text::FormItemActions),
            items,
        }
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
                    .text_body()
                    .child(kit::words(Text::VoiceFlagExplanation(flag), bardo)),
            )
            .children(kit::ways_out(Text::VoiceFlagExplanation(flag), bardo))
            .children(
                self.picker_error
                    .or_else(|| {
                        // The last check reached nothing to compare with.
                        bardo
                            .voice_list()
                            .is_some_and(|list| list.any_failed())
                            .then_some(Text::VoicesFailed)
                    })
                    .filter(|_| !loading)
                    .map(|error| kit::field_refusal(error, bardo, cx)),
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

    /// The narrator as a form: its heading with the *more* menu, what
    /// is said about the whole item, and its groups; then the bar that
    /// keeps *Save* in sight.
    fn form(&self, cx: &mut Context<Self>) -> (Form, AnyElement) {
        let flag = self.edited_flag().map(|flag| self.render_flag(flag, cx));
        let (voice, realistic) = self.render_voice(cx);
        let presets = self.preset_fields(cx);
        // A linked copy is its original's: nothing typed here is saved.
        let linked = self.sharing.read(cx).is_linked();
        let confirm = self
            .confirm
            .as_deref()
            .map(|uses| self.render_confirm(uses, cx));
        let bring = self.render_bring(cx);
        let more = self.more(cx);
        // With no project open, the main button creates in the global
        // library and the top of the form says so (#464).
        let main = self.main_save(cx);
        let bardo = self.bardo.read(cx);
        let error_for = |fields: &[PersonaFieldError]| -> Option<SharedString> {
            let error = self.field_errors.iter().find(|e| fields.contains(e))?;
            Some(tr(bardo, Text::PersonaFieldError(*error)))
        };

        let action = match self.editing {
            Some(_) => Text::SavePersona,
            None => Text::CreatePersona,
        };
        let mut heading = FormHeading::of_record(
            self.editing.map(|_| {
                self.edited_persona()
                    .map_or("", |persona| persona.details.name())
            }),
            &self.name.read(cx).value(),
            tr(bardo, Text::NewPersonaTitle),
        )
        .picture(self.look.read(cx).head_picture(cx))
        .more(Some(more), Some(TourAnchor::Control(Control::PersonaShare)));
        if self.editing.is_some() {
            heading = heading.note(if self.usage.is_empty() {
                tr(bardo, Text::PersonaUnused)
            } else {
                let places: Vec<String> = self.usage.iter().map(LibraryUse::line).collect();
                bardo
                    .text_with(Text::PersonaUsedBy, &[("places", &places.join("; "))])
                    .into()
            });
        }
        if self
            .edited_persona()
            .is_some_and(|persona| self.scope == LibraryScope::Project && persona.is_global())
        {
            heading = heading.note(tr(bardo, Text::LibraryGlobalNote));
        }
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
                Notice::Error(text) => return library::bar_refused(*text, bardo, cx),
            };
            library::bar_said(tone, text, cx)
        });

        // About the whole item, under the heading. The sharing panel
        // comes up here while a form one of its actions opened waits, and
        // with what the action did.
        let mut notices: Vec<AnyElement> = Vec::new();
        notices.extend(library::main_save_notice(bardo, main, cx));
        if self.import.read(cx).has_content() {
            notices.push(self.import.clone().into_any_element());
        }
        notices.extend(bring);
        notices.extend(flag);
        let sharing_open = self.sharing.read(cx).on_top();
        if sharing_open {
            notices.push(self.sharing.clone().into_any_element());
        }

        let groups = vec![
            FormGroup::unnamed().field(
                FormField::new(
                    tr(bardo, Text::PersonaName),
                    kit::input(&self.name).read_only(linked),
                )
                .error(error_for(NAME_ERRORS)),
            ),
            FormGroup::new(tr(bardo, Text::FormGroupVoice))
                .field(
                    // The group's heading names it: a label under it
                    // said "Voice" twice (#662).
                    FormField::unlabeled(voice)
                        .error(error_for(VOICE_ERRORS))
                        // Where the voice is kept: said while the
                        // picker is open.
                        .hint(guide::hint(
                            bardo,
                            tr(bardo, Text::PersonaVoiceHint),
                            guide::refs::PERSONAS_VOICE,
                            self.picker_open,
                        ))
                        .wide()
                        .anchor(TourAnchor::Control(Control::PersonaVoice)),
                )
                .field(
                    FormField::unlabeled(realistic)
                        .wide()
                        .anchor(TourAnchor::Control(Control::PersonaRealistic)),
                ),
            FormGroup::new(tr(bardo, Text::FormGroupWriting))
                .field(
                    FormField::new(
                        tr(bardo, Text::PersonaTone),
                        kit::text_area(&self.tone).read_only(linked),
                    )
                    .error(error_for(TONE_ERRORS)),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::PersonaScriptStyle),
                        kit::text_area(&self.script_style).read_only(linked),
                    )
                    .error(error_for(SCRIPT_STYLE_ERRORS)),
                )
                .anchor(TourAnchor::Control(Control::PersonaStyle)),
            FormGroup::new(tr(bardo, Text::PersonaPresets))
                .besides(
                    self.on_v4(bardo)
                        .then(|| kit::ways_out(Text::PresetsOnV4, bardo))
                        .flatten(),
                )
                .note(guide::hint(
                    bardo,
                    tr(
                        bardo,
                        if self.on_v4(bardo) {
                            Text::PresetsOnV4
                        } else {
                            Text::PersonaPresetsHint
                        },
                    ),
                    guide::refs::PERSONAS_PRESETS,
                    true,
                ))
                .fields(presets)
                .anchor(TourAnchor::Control(Control::PersonaPresets)),
        ];

        let bar = self.bar(cx);
        let save = kit::Save {
            id: "save-persona",
            label: tr(bardo, main.label(action)),
            bar,
            note: tr(bardo, bar.note(self.editing.is_none())),
            in_page: false,
        };
        let bar = kit::record_bar(
            confirm.into_iter().collect(),
            save,
            notice,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                if main == MainSave::CreateGlobal {
                    this.create_global(window, cx);
                } else {
                    this.save(false, window, cx);
                }
            }),
            cx,
        )
        .into_any_element();
        (
            Form {
                heading: Some(heading),
                notices,
                groups,
            },
            bar,
        )
    }
}

/// The group of a narrator's form that starts its second column where the
/// window has room for two: who it is, its voice and how it writes, then
/// how the voice is made and how it looks.
const PRESETS: usize = 3;

impl RecordForm for PersonasScreen {
    type Record = PersonaId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<PersonaId> {
        self.editing
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.changed(cx) || self.look.read(cx).unsaved(cx)
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        if self.look.read(cx).unsaved(cx) {
            return Some(Text::LeavingElsewhere);
        }
        leaving::held(self.bar(cx))
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.main_save(cx) == MainSave::CreateGlobal {
            self.create_global(window, cx);
        } else {
            self.save(false, window, cx);
        }
    }

    fn open_record(&mut self, record: PersonaId, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(record, window, cx);
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let look = self.look.read(cx);
        if look.unsaved(cx) {
            return Some(look.to_save(cx));
        }
        self.refused(cx)
    }

    fn refused(&self, cx: &App) -> Option<kit::LeadTo> {
        let missing = self.missing(cx);
        let wrong = |fields: &[PersonaFieldError]| {
            (self.field_errors.iter()).any(|error| fields.contains(error))
                || (fields.iter()).any(|error| missing == Some(Text::PersonaFieldError(*error)))
        };
        if wrong(NAME_ERRORS) {
            return Some(kit::LeadTo::field(&self.name, cx));
        }
        if wrong(VOICE_ERRORS) {
            return Some(kit::LeadTo::Button(Rc::clone(&self.to_voices)));
        }
        [
            (TONE_ERRORS, &self.tone),
            (SCRIPT_STYLE_ERRORS, &self.script_style),
        ]
        .into_iter()
        .find(|(errors, _)| wrong(errors))
        .map(|(_, field)| kit::LeadTo::field(field, cx))
    }
}

impl Render for PersonasScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collection = self.collection(cx);
        let (form, bar) = self.form(cx);
        let scroll = Some(&self.form_scroll);
        // After the groups: the look, then the sharing panel while none
        // of its forms is open (an open one shows at the top).
        let mut body = vec![
            kit::anchor_in(
                TourAnchor::Control(Control::PersonaLook),
                self.look.clone(),
                scroll,
            )
            .into_any_element(),
        ];
        let sharing = self.sharing.read(cx);
        if sharing.has_card() && !sharing.on_top() {
            body.push(
                kit::anchor_in(
                    TourAnchor::Control(Control::LibrarySharing),
                    self.sharing.clone(),
                    scroll,
                )
                .into_any_element(),
            );
        }
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Narrators, cx);
        header.help.explain(
            tr(bardo, Text::PersonasHint),
            Some(guide::refs::PERSONAS_LIBRARY),
        );
        // What the export holds was the info mark beside its button.
        header.help.explain(
            tr(bardo, Text::PersonaExportHint),
            Some(guide::refs::PERSONAS_SHARE),
        );
        header.actions = vec![Action::on(
            "new-persona",
            tr(bardo, Text::NewPersona),
            // Not over a new one's form, where the user is, nor over
            // edits it would throw away.
            kit::lead_if(
                self.editing.is_some() && !self.changed(cx),
                kit::Lead::Create,
            ),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                leaving::ask(this, None, Self::begin_new, window, cx)
            }),
        )];
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(collection);
        let mut inspector = Inspector::of_form(form, body, Some(bar)).second_from(PRESETS);
        inspector.scroll = Some(self.form_scroll.clone());
        parts.inspector = Some(inspector);
        parts.scroll = Some(self.form_scroll.clone());
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod form_tests;
