//! What the places that change a highlight's sound share (#714): the form
//! of a batch and the highlight's stage. What a voice is asked for, and the
//! soundtrack: choosing one, hearing it, bringing a file and composing one.
//! The rules live in `bardo_app`.

use std::time::{Duration, Instant};

use bardo_app::bardo_domain::{
    ContentLanguage, JobState, PersonaId, ProjectId, Provider, Soundtrack, SoundtrackId,
    UiLanguage, VoiceChoice, VoiceTreatment,
};
use bardo_app::{
    Bardo, BudgetConsent, MusicUnavailable, SoundtrackError, SoundtrackPlayer, Speaker,
    SpendEstimate, Text,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, PathPromptOptions, SharedString,
    Subscription, Task, Window, div,
};

use crate::highlights::{Choice, Picker, called, how_it_goes, open_keys};
use crate::icons::Lucide;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};

/// How often a soundtrack that plays is looked at.
const TICK: Duration = Duration::from_millis(250);
/// How long it plays on with nobody seeing it.
const UNSEEN: Duration = Duration::from_secs(2);

pub(crate) fn picker<T: Clone + PartialEq + 'static>(
    window: &mut Window,
    cx: &mut App,
) -> Picker<T> {
    cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx))
}

pub(crate) fn fill<T: Clone + PartialEq + 'static>(
    picker: &Picker<T>,
    choices: Vec<Choice<T>>,
    chosen: Option<&T>,
    window: &mut Window,
    cx: &mut App,
) {
    picker.update(cx, |select, cx| {
        select.set_items(SearchableVec::new(choices), window, cx);
        match chosen {
            Some(chosen) => select.set_selected_value(chosen, window, cx),
            None => select.set_selected_index(None, window, cx),
        }
    });
}

/// How a person is called: by the name given, or by number.
pub(crate) fn speaker_name(bardo: &Bardo, speaker: &Speaker) -> String {
    called(bardo, speaker.number, speaker.name.as_deref())
}

/// The languages a dub or captions can be in, as a picker's rows.
pub(crate) fn language_choices(bardo: &Bardo) -> Vec<Choice<ContentLanguage>> {
    ContentLanguage::ALL
        .map(|language| Choice {
            value: language,
            title: tr(bardo, Text::ContentLanguageName(language)),
        })
        .to_vec()
}

/// The user asks something else of the voice.
pub(crate) struct VoiceAsked(pub(crate) VoiceChoice);

/// What is asked of the voice: as filmed, cleaned or changed, into whose,
/// and for whom.
pub(crate) struct VoiceFields {
    bardo: Entity<Bardo>,
    choice: VoiceChoice,
    narrators: Vec<(PersonaId, String)>,
    people: Vec<Speaker>,
    narrator: Picker<PersonaId>,
    speaker: Picker<Option<u32>>,
    /// The language a dub is into (#718), and the one it starts as.
    dub: Picker<ContentLanguage>,
    published: ContentLanguage,
    /// The language the pickers are in; `None` when they show something
    /// else than what is chosen.
    shown_in: Option<UiLanguage>,
    _picked: [Subscription; 3],
}

impl EventEmitter<VoiceAsked> for VoiceFields {}

impl VoiceFields {
    pub(crate) fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (narrator, speaker) = (picker(window, cx), picker(window, cx));
        let dub = picker(window, cx);
        let picked = [
            cx.subscribe(
                &narrator,
                |this: &mut Self, _, event: &SelectEvent<SearchableVec<Choice<PersonaId>>>, cx| {
                    if let SelectEvent::Confirm(Some(id)) = event {
                        let narrator = Some(*id);
                        this.ask(|choice| choice.narrator = narrator, cx);
                    }
                },
            ),
            cx.subscribe(
                &speaker,
                |this: &mut Self,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<Option<u32>>>>,
                 cx| {
                    if let SelectEvent::Confirm(Some(speaker)) = event {
                        let speaker = *speaker;
                        this.ask(|choice| choice.speaker = speaker, cx);
                    }
                },
            ),
            cx.subscribe(
                &dub,
                |this: &mut Self,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<ContentLanguage>>>,
                 cx| {
                    if let SelectEvent::Confirm(Some(language)) = event {
                        let language = *language;
                        this.ask(|choice| choice.language = language, cx);
                    }
                },
            ),
        ];
        Self {
            bardo,
            choice: VoiceChoice::default(),
            narrators: Vec::new(),
            people: Vec::new(),
            narrator,
            speaker,
            dub,
            published: ContentLanguage::default(),
            shown_in: None,
            _picked: picked,
        }
    }

    /// The language a dub starts as: the channel's.
    pub(crate) fn publish_in(&mut self, language: ContentLanguage) {
        self.published = language;
    }

    /// Shows `choice`, with the narrators whose voice can be lent and the
    /// people heard.
    pub(crate) fn show(
        &mut self,
        choice: VoiceChoice,
        narrators: Vec<(PersonaId, String)>,
        people: Vec<Speaker>,
        cx: &mut Context<Self>,
    ) {
        if (self.choice, &self.narrators, &self.people) == (choice, &narrators, &people) {
            return;
        }
        self.choice = choice;
        self.narrators = narrators;
        self.people = people;
        self.shown_in = None;
        cx.notify();
    }

    pub(crate) fn choice(&self) -> VoiceChoice {
        self.choice
    }

    fn ask(&mut self, change: impl FnOnce(&mut VoiceChoice), cx: &mut Context<Self>) {
        change(&mut self.choice);
        self.shown_in = None;
        cx.emit(VoiceAsked(self.choice));
        cx.notify();
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let language = bardo.ui_language();
        if self.shown_in == Some(language) {
            return;
        }
        self.shown_in = Some(language);
        let narrators = self
            .narrators
            .iter()
            .map(|(id, name)| Choice {
                value: *id,
                title: name.clone().into(),
            })
            .collect();
        let everyone = Choice {
            value: None,
            title: tr(bardo, Text::SoundEveryone),
        };
        let people = std::iter::once(everyone)
            .chain(self.people.iter().map(|speaker| Choice {
                value: Some(speaker.number),
                title: speaker_name(bardo, speaker).into(),
            }))
            .collect();
        fill(
            &self.narrator,
            narrators,
            self.choice.narrator.as_ref(),
            window,
            cx,
        );
        fill(
            &self.speaker,
            people,
            Some(&self.choice.speaker),
            window,
            cx,
        );
        let languages = language_choices(self.bardo.read(cx));
        fill(
            &self.dub,
            languages,
            Some(&self.choice.language),
            window,
            cx,
        );
    }
}

impl Render for VoiceFields {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.relabel(window, cx);
        let bardo = self.bardo.read(cx);
        let treatment = self.choice.treatment;
        let how = kit::segmented(
            "voice-treatment",
            VoiceTreatment::ALL.map(|treatment| tr(bardo, Text::SoundTreatment(treatment))),
            VoiceTreatment::ALL
                .into_iter()
                .position(|choice| choice == treatment),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(treatment) = VoiceTreatment::ALL.get(*picked).copied() {
                    let published = this.published;
                    this.ask(
                        |choice| {
                            if choice.treatment != treatment && treatment == VoiceTreatment::Dub {
                                choice.language = published;
                            }
                            choice.treatment = treatment;
                        },
                        cx,
                    );
                }
            }),
            cx,
        );
        let voice = kit::field(
            tr(bardo, Text::SoundVoice),
            None,
            h_flex().child(how).into_any_element(),
            Some(
                kit::field_note(tr(bardo, Text::SoundTreatmentHint(treatment)), cx)
                    .into_any_element(),
            ),
        );
        // The two labels read as one sentence: whose voice changes, then
        // into whose.
        let narrator = (treatment == VoiceTreatment::Change).then(|| {
            let control = if self.narrators.is_empty() {
                kit::notice(Tone::Warning, tr(bardo, Text::SoundNarratorsNone), cx)
                    .into_any_element()
            } else {
                kit::select(&self.narrator)
                    .placeholder(tr(bardo, Text::SoundNarratorPick))
                    .into_any_element()
            };
            kit::field(tr(bardo, Text::SoundNarrator), None, control, None)
        });
        // With one person there is nobody to leave as filmed.
        let several = self.people.len() > 1 || self.choice.speaker.is_some();
        let one_of_them = matches!(treatment, VoiceTreatment::Clean | VoiceTreatment::Change);
        let whose = (one_of_them && several).then(|| {
            kit::field(
                tr(
                    bardo,
                    match treatment {
                        VoiceTreatment::Change => Text::SoundWhoseChange,
                        _ => Text::SoundWhoseClean,
                    },
                ),
                None,
                kit::select(&self.speaker).into_any_element(),
                self.choice.speaker.is_some().then(|| {
                    kit::field_note(tr(bardo, Text::SoundWhoseHint), cx).into_any_element()
                }),
            )
        });
        let dub = (treatment == VoiceTreatment::Dub).then(|| {
            let control = kit::select(&self.dub).into_any_element();
            kit::field(tr(bardo, Text::SoundDubLanguage), None, control, None)
        });
        v_flex()
            .gap_3()
            .child(voice)
            .children(dub)
            .children(whose)
            .children(narrator)
    }
}

/// The soundtrack a place has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Under {
    Nothing,
    Track(SoundtrackId),
    /// One the video keeps, removed from the profile's since.
    Removed,
}

/// Why what the picker shows is not the soundtrack its place has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unsettled {
    /// The one chosen must be heard first.
    Unheard,
    /// The one asked for is still being composed.
    Composing,
}

impl Unsettled {
    /// `composing` is how the job of the one asked for here stands. Once it
    /// is done the track is about to be chosen.
    fn of(waiting: bool, composing: Option<JobState>) -> Option<Self> {
        match composing {
            _ if waiting => Some(Self::Unheard),
            Some(state) if state.is_active() || state == JobState::Done => Some(Self::Composing),
            _ => None,
        }
    }

    pub(crate) fn says(self) -> Text {
        match self {
            Self::Unheard => Text::SoundtrackUnheard,
            Self::Composing => Text::SoundtrackUnfinished,
        }
    }
}

/// The user chose another soundtrack, or none.
pub(crate) struct SoundtrackChosen(pub(crate) Option<SoundtrackId>);

/// The soundtrack: which one, how it sounds, and where another comes from.
pub(crate) struct SoundtrackPicker {
    bardo: Entity<Bardo>,
    /// Whose keys and budgets pay for composing, and how long one is.
    payer: Option<ProjectId>,
    length: Duration,
    /// What the place has.
    under: Under,
    /// Chosen here and not given yet: it has to be heard first.
    waiting: Option<SoundtrackId>,
    tracks: Vec<Soundtrack>,
    picker: Picker<Under>,
    shown_in: Option<UiLanguage>,
    prompt: Entity<InputState>,
    composing: bool,
    provider: Provider,
    ask: Option<SpendEstimate>,
    /// The one asked for here: it is chosen once it is there.
    asked: Option<SoundtrackId>,
    /// The one to delete, once the user says so.
    deleting: Option<SoundtrackId>,
    player: Option<SoundtrackPlayer>,
    /// When it was last on screen: it plays only where it can be stopped.
    drawn: Instant,
    ticking: Option<Task<()>>,
    problem: Option<Text>,
    dialog: Option<Task<()>>,
    _picked: [Subscription; 2],
}

impl EventEmitter<SoundtrackChosen> for SoundtrackPicker {}

impl SoundtrackPicker {
    pub(crate) fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let select = picker(window, cx);
        let prompt = cx.new(|cx| InputState::new(window, cx));
        let picked = [
            cx.subscribe(
                &select,
                |this: &mut Self, _, event: &SelectEvent<SearchableVec<Choice<Under>>>, cx| {
                    if let SelectEvent::Confirm(Some(under)) = event {
                        this.choose(*under, cx);
                    }
                },
            ),
            cx.subscribe(&prompt, |this: &mut Self, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.problem = None;
                    cx.notify();
                }
            }),
        ];
        Self {
            bardo,
            payer: None,
            length: Duration::ZERO,
            under: Under::Nothing,
            waiting: None,
            tracks: Vec::new(),
            picker: select,
            shown_in: None,
            prompt,
            composing: false,
            provider: Provider::ElevenLabs,
            ask: None,
            asked: None,
            deleting: None,
            player: None,
            drawn: Instant::now(),
            ticking: None,
            problem: None,
            dialog: None,
            _picked: picked,
        }
    }

    /// Another place shows it: nothing begun in the last one stays.
    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        self.player = None;
        self.waiting = None;
        self.composing = false;
        self.ask = None;
        self.asked = None;
        self.deleting = None;
        self.problem = None;
        cx.notify();
    }

    /// Shows what the place has now, and what the jobs brought. Call it
    /// whenever one moves.
    pub(crate) fn show(
        &mut self,
        under: Under,
        payer: Option<ProjectId>,
        length: Duration,
        cx: &mut Context<Self>,
    ) {
        self.under = under;
        self.payer = payer;
        self.length = length;
        self.load(cx);
        // The one composed for here is there: it is the one chosen.
        if let Some(asked) = self.asked
            && self.tracks.iter().any(|track| track.id == asked)
        {
            self.asked = None;
            self.composing = false;
            self.choose(Under::Track(asked), cx);
        }
        cx.notify();
    }

    fn load(&mut self, cx: &App) {
        self.tracks = self.bardo.read(cx).soundtracks().unwrap_or_else(|error| {
            tracing::warn!("the soundtracks were not read: {error}");
            Vec::new()
        });
        self.shown_in = None;
    }

    /// Whether what it shows is yet to become its place's soundtrack:
    /// nothing should be made meanwhile, since it would go without.
    pub(crate) fn unsettled(&self, cx: &App) -> Option<Unsettled> {
        let job = (self.asked).and_then(|_| self.bardo.read(cx).soundtrack_job());
        Unsettled::of(self.waiting.is_some(), job.map(|job| job.state()))
    }

    /// The place takes other options: the one waiting to be heard goes.
    pub(crate) fn forget_waiting(&mut self) {
        self.waiting = None;
    }

    /// Nobody sees it any more: it stops playing.
    pub(crate) fn stop(&mut self) {
        self.player = None;
    }

    pub(crate) fn say(&mut self, problem: Text, cx: &mut Context<Self>) {
        self.problem = Some(problem);
        self.shown_in = None;
        cx.notify();
    }

    /// The one the picker shows.
    fn track(&self) -> Option<&Soundtrack> {
        let id = match (self.waiting, self.under) {
            (Some(id), _) | (None, Under::Track(id)) => id,
            _ => return None,
        };
        self.tracks.iter().find(|track| track.id == id)
    }

    fn choose(&mut self, under: Under, cx: &mut Context<Self>) {
        self.problem = None;
        self.deleting = None;
        self.waiting = None;
        self.shown_in = None;
        let chosen = match under {
            Under::Nothing => None,
            Under::Removed => return cx.notify(),
            Under::Track(id) => Some(id),
        };
        if self
            .player
            .as_ref()
            .is_some_and(|player| Some(player.soundtrack()) != chosen)
        {
            self.player = None;
        }
        let must_hear =
            (self.tracks.iter()).any(|track| Some(track.id) == chosen && track.must_be_heard());
        if must_hear {
            self.waiting = chosen;
        } else {
            self.under = under;
            cx.emit(SoundtrackChosen(chosen));
        }
        cx.notify();
    }

    fn toggle(&mut self, id: SoundtrackId, cx: &mut Context<Self>) {
        self.problem = None;
        if (self.player.as_ref()).is_none_or(|player| player.soundtrack() != id) {
            self.player = None;
            match self.bardo.read(cx).play_soundtrack(id) {
                Ok(player) => self.player = Some(player),
                Err(error) => {
                    tracing::warn!("a soundtrack does not play: {error}");
                    return self.say(error.message(), cx);
                }
            }
            // It counts as heard from now on.
            self.load(cx);
        }
        if let Some(Err(error)) = self.player.as_mut().map(SoundtrackPlayer::toggle) {
            self.problem = Some(error.message());
        } else if self.waiting == Some(id) {
            self.choose(Under::Track(id), cx);
        }
        self.tick(cx);
        cx.notify();
    }

    /// Looks after what plays: its button turns back at the end, and it
    /// stops once its place left the screen.
    fn tick(&mut self, cx: &mut Context<Self>) {
        self.drawn = Instant::now();
        self.ticking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let playing = this.update(cx, |this, cx| {
                    if this.drawn.elapsed() > UNSEEN {
                        this.player = None;
                    }
                    // Drawn again, it is seen again.
                    cx.notify();
                    this.player
                        .as_ref()
                        .is_some_and(SoundtrackPlayer::is_playing)
                });
                if !playing.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    fn delete(&mut self, id: SoundtrackId, cx: &mut Context<Self>) {
        self.problem = None;
        self.deleting = None;
        match self.bardo.read(cx).delete_soundtrack(id) {
            Ok(()) => {
                self.player = None;
                self.load(cx);
                if self.waiting == Some(id) {
                    self.waiting = None;
                }
                cx.emit(SoundtrackDeleted);
            }
            Err(error) => {
                tracing::info!("a soundtrack was not deleted: {error}");
                self.problem = Some(error.message());
            }
        }
        cx.notify();
    }

    /// Asks for a sound file, and takes it off the UI thread.
    fn import(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        let bardo = self.bardo.read(cx);
        let import = bardo.soundtrack_import();
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(bardo, Text::SoundtrackImport)),
        });
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let taken = match chosen.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => {
                        let taken = cx
                            .background_executor()
                            .spawn(async move { import.run(&path) })
                            .await;
                        taken.map(Some).map_err(|error| {
                            tracing::info!("a soundtrack was not taken: {error}");
                            error.message()
                        })
                    }
                    None => Ok(None),
                },
                Ok(Err(_)) => Err(Text::FileDialogFailed),
                Ok(Ok(None)) | Err(_) => Ok(None),
            };
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                match taken {
                    Ok(Some(track)) => {
                        this.load(cx);
                        this.choose(Under::Track(track.id), cx);
                    }
                    Ok(None) => {}
                    Err(problem) => this.problem = Some(problem),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn compose(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.problem = None;
        self.ask = None;
        let prompt = self.prompt.read(cx).value();
        let asked = self.bardo.read(cx).compose_soundtrack(
            self.payer,
            &prompt,
            self.provider,
            self.length,
            consent,
        );
        match asked {
            Ok((_, id)) => self.asked = Some(id),
            Err(SoundtrackError::OverBudget(estimate)) => self.ask = Some(estimate),
            Err(error) => {
                tracing::info!("no soundtrack is composed: {error}");
                self.problem = Some(error.message());
            }
        }
        cx.notify();
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let language = bardo.ui_language();
        if self.shown_in == Some(language) {
            return;
        }
        self.shown_in = Some(language);
        let placeholder = tr(bardo, Text::SoundtrackPromptPlaceholder);
        let other = |under, text| Choice {
            value: under,
            title: tr(bardo, text),
        };
        let removed =
            (self.under == Under::Removed).then(|| other(Under::Removed, Text::SoundtrackRemoved));
        let choices = std::iter::once(other(Under::Nothing, Text::SoundtrackNone))
            .chain(removed)
            .chain(self.tracks.iter().map(|track| Choice {
                value: Under::Track(track.id),
                title: format!("{} · {}", track.name, bardo.clock(track.duration.as_secs())).into(),
            }))
            .collect();
        let chosen = self.waiting.map_or(self.under, Under::Track);
        fill(&self.picker, choices, Some(&chosen), window, cx);
        self.prompt.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
    }

    /// Composing one: what it sounds like, who composes it and what for.
    fn composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let offers = bardo
            .soundtrack_offers(self.payer, self.length)
            .unwrap_or_default();
        let segments = offers
            .iter()
            .map(|offer| {
                let name = bardo.text(Text::MusicProviderName(offer.provider));
                let label = match &offer.estimate {
                    Some(estimate) if !estimate.is_partial() => {
                        format!("{name} · {}", bardo.money(estimate.total()))
                    }
                    _ => name.into_owned(),
                };
                kit::Segment::from(SharedString::from(label))
            })
            .collect::<Vec<_>>();
        let offer = offers.iter().find(|offer| offer.provider == self.provider);
        let price = offer
            .and_then(|offer| offer.estimate.as_ref())
            .and_then(|estimate| usual_price(bardo, estimate));
        let at = offers
            .iter()
            .position(|offer| offer.provider == self.provider);
        let held = offer
            .and_then(|offer| offer.unavailable)
            .map(|why| match why {
                MusicUnavailable::TooLong { longest } => bardo.text_with(
                    Text::SoundtrackTooLong,
                    &[
                        (
                            "provider",
                            &bardo.text(Text::MusicProviderName(self.provider)),
                        ),
                        ("length", &bardo.clock(longest.as_secs())),
                    ],
                ),
                MusicUnavailable::NeedsKey(Provider::Gemini) => {
                    bardo.text(Text::MusicTrackMissingGeminiKey).into_owned()
                }
                MusicUnavailable::NeedsKey(_) => {
                    bardo.text(Text::MusicTrackMissingKey).into_owned()
                }
            });
        let keys = offer
            .is_some_and(|offer| matches!(offer.unavailable, Some(MusicUnavailable::NeedsKey(_))))
            .then(|| open_keys("open-keys-to-compose", kit::Rank::Secondary, bardo));
        let who = kit::segmented(
            "soundtrack-provider",
            segments,
            at,
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(offer) = offers.get(*picked) {
                    this.provider = offer.provider;
                    this.ask = None;
                    this.problem = None;
                    cx.notify();
                }
            }),
            cx,
        );
        let hint = bardo.text_with(
            Text::SoundtrackComposeHint,
            &[
                ("length", &bardo.clock(self.length.as_secs())),
                (
                    "provider",
                    &bardo.text(Text::MusicProviderName(self.provider)),
                ),
            ],
        );
        let ask = self.ask.as_ref().map(|estimate| {
            budget_question(
                "soundtrack-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.compose(BudgetConsent::Confirmed, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.ask = None;
                    cx.notify();
                }),
            )
        });
        let buttons = ask.is_none().then(|| {
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    kit::paid(
                        "compose-soundtrack",
                        tr(bardo, Text::SoundtrackComposeStart),
                        kit::Rank::Secondary,
                        price,
                    )
                    .disabled(held.is_some())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.compose(BudgetConsent::Ask, cx)
                    })),
                )
                .children(keys)
                .child(
                    kit::button(
                        "close-composer",
                        tr(bardo, Text::SourceCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.composing = false;
                        this.ask = None;
                        cx.notify();
                    })),
                )
        });
        kit::well(cx)
            .p_3()
            .gap_3()
            .child(kit::field(
                tr(bardo, Text::SoundtrackPrompt),
                None,
                kit::input(&self.prompt).into_any_element(),
                None,
            ))
            .child(
                v_flex()
                    .gap_1()
                    .child(h_flex().child(who))
                    .child(kit::field_note(hint, cx)),
            )
            .children(held.map(|why| kit::notice(Tone::Warning, why, cx)))
            .children(ask)
            .children(buttons)
            .into_any_element()
    }

    /// One being composed, or why the last one asked for here is not there.
    fn job(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let job = bardo.soundtrack_job()?;
        let id = job.id();
        match job.state() {
            state if state.is_active() => Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(gpui_kit::component::spinner::Spinner::new())
                    .child(
                        div()
                            .flex_1()
                            .child(tr(bardo, how_it_goes(&job, Text::SoundtrackComposing))),
                    )
                    .child(
                        kit::button(
                            "stop-composing",
                            tr(bardo, Text::ReadingStop),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                if let Err(error) = this.bardo.read(cx).cancel_job(id) {
                                    tracing::info!("composing was not stopped: {error}");
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element(),
            ),
            state if self.asked.is_some() && state != JobState::Done => {
                let (tone, says) = match state {
                    JobState::Failed => (Tone::Danger, Text::SoundtrackFailed),
                    _ => (Tone::Neutral, Text::SoundtrackStopped),
                };
                let details = job.failure().map(|failure| {
                    kit::details(
                        "soundtrack-failure",
                        tr(bardo, Text::Details),
                        vec![SharedString::from(failure.detail.clone())],
                    )
                });
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::notice(tone, tr(bardo, says), cx))
                        .children(details)
                        .into_any_element(),
                )
            }
            _ => None,
        }
    }
}

/// A soundtrack was removed: the place may have had it.
pub(crate) struct SoundtrackDeleted;

impl EventEmitter<SoundtrackDeleted> for SoundtrackPicker {}

impl Render for SoundtrackPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn = Instant::now();
        self.relabel(window, cx);
        let job = self.job(cx);
        let at_work =
            (self.bardo.read(cx).soundtrack_job()).is_some_and(|job| job.state().is_active());
        let composer = (self.composing && !at_work).then(|| self.composer(cx));
        let bardo = self.bardo.read(cx);
        let track = self.track();
        let playing = self
            .player
            .as_ref()
            .is_some_and(|player| player.is_playing());
        let buttons = track.map(|track| {
            let id = track.id;
            let (icon, says) = if playing {
                (IconName::Pause, Text::MusicTrackPause)
            } else {
                (IconName::Play, Text::MusicTrackPlay)
            };
            h_flex()
                .gap_1()
                .child(
                    kit::icon_button(
                        "play-soundtrack",
                        icon,
                        tr(bardo, says),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle(id, cx))),
                )
                .child(
                    kit::icon_button(
                        "delete-soundtrack",
                        Lucide::Trash,
                        tr(bardo, Text::SoundtrackDelete),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.deleting = Some(id);
                            cx.notify();
                        },
                    )),
                )
        });
        let deleting = track
            .filter(|track| self.deleting == Some(track.id))
            .map(|track| {
                let id = track.id;
                v_flex()
                    .gap_2()
                    .child(kit::notice(
                        Tone::Warning,
                        tr(bardo, Text::SoundtrackDeleteAsk),
                        cx,
                    ))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                kit::button(
                                    "confirm-delete-soundtrack",
                                    tr(bardo, Text::SoundtrackDelete),
                                    kit::Rank::Danger,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, _, cx| this.delete(id, cx),
                                )),
                            )
                            .child(
                                kit::button(
                                    "keep-soundtrack",
                                    tr(bardo, Text::SourceCancel),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.deleting = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
            });
        let marks = track.into_iter().flat_map(|track| {
            [
                // The notice that asks to play it says so too.
                (
                    track.may_have_vocals() && self.waiting.is_none(),
                    Text::MusicTrackMarkVocals,
                ),
                (track.is_short(), Text::SoundtrackShort),
            ]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, says)| kit::chip(Tone::Warning, tr(bardo, says), cx))
            .collect::<Vec<_>>()
        });
        let marks = marks.collect::<Vec<_>>();
        let hear = (self.waiting.is_some())
            .then(|| kit::notice(Tone::Warning, tr(bardo, Text::SoundtrackPlayFirst), cx));
        let more = (composer.is_none()).then(|| {
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    kit::button(
                        "import-soundtrack",
                        tr(bardo, Text::SoundtrackImport),
                        kit::Rank::Secondary,
                    )
                    .disabled(self.dialog.is_some())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import(cx))),
                )
                .child(
                    kit::button(
                        "open-composer",
                        tr(bardo, Text::SoundtrackCompose),
                        kit::Rank::Secondary,
                    )
                    .disabled(at_work)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.composing = true;
                        this.problem = None;
                        this.asked = None;
                        cx.notify();
                    })),
                )
        });
        let row = h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().child(kit::select(&self.picker)))
            .children(buttons);
        v_flex()
            .gap_2()
            .child(kit::field(
                tr(bardo, Text::SoundtrackLabel),
                None,
                row.into_any_element(),
                Some(kit::field_note(tr(bardo, Text::SoundtrackHint), cx).into_any_element()),
            ))
            .children((!marks.is_empty()).then(|| h_flex().flex_wrap().gap_2().children(marks)))
            .children(deleting)
            .children(hear)
            .children(
                self.problem
                    .map(|problem| kit::notice(Tone::Danger, tr(bardo, problem), cx)),
            )
            .children(job)
            .children(composer)
            .children(more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soundtrack_not_heard_or_still_composing_is_not_settled() {
        assert_eq!(Unsettled::of(false, None), None);
        assert_eq!(Unsettled::of(true, None), Some(Unsettled::Unheard));
        for state in [JobState::Queued, JobState::Running, JobState::Done] {
            assert_eq!(
                Unsettled::of(false, Some(state)),
                Some(Unsettled::Composing)
            );
        }
        // Without it the user goes on.
        for state in [JobState::Failed, JobState::Cancelled] {
            assert_eq!(Unsettled::of(false, Some(state)), None);
        }
    }
}
