//! Making highlights in a batch (#711): the form that asks once for all the
//! kept ones, and the videos made of them, side by side and played one
//! after the other. What each step does and why one stops lives in
//! `bardo_app`.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::kit::Button;
use bardo_app::bardo_domain::{
    BatchOptions, CaptionLanguage, ContentLanguage, HighlightFrame, HighlightState, MakingGoal,
    MakingHalt, MakingStep, OnScreenCredit, OpeningLine, OptionSet, OptionSetId, Provider,
    SourceVideoId, TouchChoice, TranslationShown, VideoFormat, VideoProjectId, VoiceChoice,
    VoiceTreatment, WordList,
};
use bardo_app::{
    Bardo, BatchPlan, BudgetConsent, Control, HighlightError, HighlightHome, MadeState, MadeVideo,
    Played, ResultPlayer, SpendEstimate, Text, TourAnchor,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{
    Disableable as _, IconName, Selectable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, ImageSource, ObjectFit, PathPromptOptions,
    RenderImage, SharedString, Subscription, Task, Window, div, img,
};

use super::HighlightsScreen;
use super::finding::{Choice, PICTURE_AT, Picker};
use super::transcript::{SourceTab, how_it_goes, is_narrow};
use crate::batches::BatchesMoved;
use crate::caption_languages::{CaptionFields, CaptionsAsked};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::narrated::{PartOptions, PartsAsked};
use crate::parts::{Fact, Form, FormField, FormGroup, FormHeading, Price};
use crate::projects::on_screen_name;
use crate::shell::tr;
use crate::sound::{
    SoundtrackChosen, SoundtrackDeleted, SoundtrackPicker, Under, VoiceAsked, VoiceFields,
};
use crate::spend::{budget_question, review_cost, usual_price};
use crate::touches::{WordField, mark_picture};

/// What the form keeps outside its options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kept {
    Mark,
    Masked,
    Fillers,
}

/// How large the channel's mark is beside its button.
const MARK: f32 = 32.;
/// How high the picture of a video made is.
const PICTURE: f32 = 64.;
/// The narrowest a video made is where they fill the width, in px at 100%.
const RESULT_LEAST: f32 = 360.;
/// The player's picture: how high, and the most it is wide.
const SCREEN: (f32, f32) = (220., 390.);
/// The same in a narrow window.
const NARROW_SCREEN: (f32, f32) = (120., 214.);
/// Enlarged, for watching a vertical video closely.
const LARGE_SCREEN: (f32, f32) = (440., 480.);
/// The most of the window's height the player's picture takes.
const SCREEN_SHARE: f32 = 0.4;
const LARGE_SHARE: f32 = 0.6;

/// What would pass a budget, waiting for the user's answer.
struct Asked {
    estimate: SpendEstimate,
    what: AskedFor,
}

#[derive(Clone, Copy, PartialEq)]
enum AskedFor {
    /// The batch itself.
    Start,
    /// A video that halted.
    GoOn(VideoProjectId),
    /// All of them.
    AllGoOn,
}

/// The videos made, being played.
struct Playing {
    held: ResultPlayer,
    frame: Option<Arc<RenderImage>>,
    /// The videos to play, and which one this is.
    queue: Vec<VideoProjectId>,
    at: usize,
    /// The source plays instead: it goes with the next frame, which can
    /// free its picture.
    leaving: bool,
    seek: Entity<SliderState>,
    /// The user holds the seek line: playing does not move it.
    seeking: bool,
    _moved: Subscription,
}

impl Playing {
    fn video(&self) -> VideoProjectId {
        self.queue[self.at]
    }
}

/// The captions' language once the voice is asked as `voice`: a dub brings
/// captions in its language, and they go when it does, unless the user
/// chose another.
fn captions_with(batch: &BatchOptions, voice: VoiceChoice) -> CaptionLanguage {
    let (has, before) = (batch.options.language, batch.options.sound.voice.dub());
    let follows = match before {
        Some(before) => has.target() == Some(before),
        None => has.shown == TranslationShown::Off,
    };
    match voice.dub() {
        _ if !follows || voice.dub() == before => has,
        Some(language) => CaptionLanguage {
            shown: match has.shown {
                TranslationShown::Off => TranslationShown::Instead,
                shown => shown,
            },
            language,
        },
        None => CaptionLanguage::default(),
    }
}

/// Nothing more is to be made of it.
fn has_arrived(made: &MadeVideo) -> bool {
    matches!(made.state, MadeState::Made(_)) && !made.can_go_on
}

fn is_under_way(made: &MadeVideo) -> bool {
    matches!(made.state, MadeState::Working(..) | MadeState::Waiting(_))
}

pub(super) struct Batch {
    source: Option<SourceVideoId>,
    asking: bool,
    options: BatchOptions,
    /// What nobody read is heard first.
    hear: bool,
    plan: Option<Result<BatchPlan, Text>>,
    ask: Option<Asked>,
    /// The question just asked scrolls into view.
    reveal_ask: Rc<Cell<bool>>,
    frame: Picker<HighlightFrame>,
    goal: Picker<MakingGoal>,
    on_screen: Picker<OnScreenCredit>,
    sets: Vec<OptionSet>,
    set: Picker<OptionSetId>,
    /// What is asked of the voice, and the soundtrack.
    voice: Entity<VoiceFields>,
    /// The other language of their captions (#718).
    languages: Entity<CaptionFields>,
    soundtrack: Entity<SoundtrackPicker>,
    /// What a narrator says around each (#715).
    parts: Entity<PartOptions>,
    /// The named options picked, while nothing of them was changed.
    picked: Option<OptionSetId>,
    /// The name being typed for the options, when they are being saved.
    naming: bool,
    name: Entity<InputState>,
    /// Whose the highlights are, and the picture of its mark.
    home: Option<HighlightHome>,
    mark: Option<ImageSource>,
    masked: WordField,
    fillers: WordField,
    /// What of the text and the rhythm was not kept, and why.
    refused: Option<(Kept, Text)>,
    dialog: Option<Task<()>>,
    /// What came of saving or deleting named options.
    said: Option<(Tone, Text)>,
    made: Vec<MadeVideo>,
    playing: Option<Playing>,
    /// The pickers show something else than what is chosen.
    stale: bool,
    _changes: Vec<Subscription>,
}

impl Batch {
    pub(super) fn new(
        bardo: Entity<Bardo>,
        window: &mut Window,
        cx: &mut Context<HighlightsScreen>,
    ) -> Self {
        fn picker<T: Clone + PartialEq + 'static>(
            window: &mut Window,
            cx: &mut Context<HighlightsScreen>,
        ) -> Picker<T> {
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx))
        }
        let frame = picker(window, cx);
        let goal = picker(window, cx);
        let on_screen = picker(window, cx);
        let set = picker(window, cx);
        let name = cx.new(|cx| InputState::new(window, cx));
        let voice = cx.new(|cx| VoiceFields::new(bardo.clone(), window, cx));
        let languages = cx.new(|cx| CaptionFields::new(bardo.clone(), window, cx));
        let soundtrack = cx.new(|cx| SoundtrackPicker::new(bardo.clone(), window, cx));
        let parts = cx.new(|cx| PartOptions::new(bardo, window, cx));
        let [masked, fillers] = std::array::from_fn(|_| WordField::new(window, cx));
        let mut changes = vec![
            cx.subscribe(
                &frame,
                |this, _, event: &SelectEvent<SearchableVec<Choice<HighlightFrame>>>, cx| {
                    let SelectEvent::Confirm(Some(frame)) = event else {
                        return;
                    };
                    let frame = *frame;
                    this.change_batch(|batch| batch.options.frame = frame, cx);
                },
            ),
            cx.subscribe(
                &goal,
                |this, _, event: &SelectEvent<SearchableVec<Choice<MakingGoal>>>, cx| {
                    let SelectEvent::Confirm(Some(goal)) = event else {
                        return;
                    };
                    let goal = *goal;
                    this.change_batch(|batch| batch.goal = goal, cx);
                },
            ),
            cx.subscribe(
                &on_screen,
                |this, _, event: &SelectEvent<SearchableVec<Choice<OnScreenCredit>>>, cx| {
                    let SelectEvent::Confirm(Some(choice)) = event else {
                        return;
                    };
                    let choice = *choice;
                    this.change_batch(|batch| batch.options.places.on_screen = choice, cx);
                },
            ),
            cx.subscribe(
                &set,
                |this, _, event: &SelectEvent<SearchableVec<Choice<OptionSetId>>>, cx| {
                    let SelectEvent::Confirm(Some(id)) = event else {
                        return;
                    };
                    this.take_set(*id, cx);
                },
            ),
            cx.subscribe(&name, |this, _, event, cx| match event {
                InputEvent::PressEnter { .. } => this.save_set(cx),
                InputEvent::Change => {
                    this.batch.said = None;
                    cx.notify();
                }
                _ => {}
            }),
        ];
        // A soundtrack to be heard or composed first holds the start.
        changes.push(cx.observe(&soundtrack, |_, _, cx| cx.notify()));
        changes.extend([
            cx.subscribe(&voice, |this, _, VoiceAsked(asked), cx| {
                let asked = *asked;
                this.change_batch(
                    |batch| {
                        batch.options.language = captions_with(batch, asked);
                        batch.options.sound.voice = asked;
                    },
                    cx,
                );
                this.show_sound(cx);
            }),
            cx.subscribe(&languages, |this, _, CaptionsAsked(asked), cx| {
                let asked = *asked;
                this.change_batch(|batch| batch.options.language = asked, cx);
            }),
            cx.subscribe(&parts, |this, _, PartsAsked(asked), cx| {
                let asked = *asked;
                this.change_batch(|batch| batch.options.narration = asked, cx);
            }),
            cx.subscribe(&soundtrack, |this, _, SoundtrackChosen(chosen), cx| {
                let chosen = *chosen;
                this.change_batch(|batch| batch.options.sound.soundtrack = chosen, cx);
            }),
            cx.subscribe(&soundtrack, |this, _, _: &SoundtrackDeleted, cx| {
                // Named options may have it too.
                if let Some(kept) = this.batch.kept(this.bardo.read(cx)) {
                    this.batch.options = kept;
                }
                this.show_sound(cx);
                this.plan_batch(cx);
                cx.notify();
            }),
        ]);
        changes.extend([&masked, &fillers].map(|field| {
            cx.subscribe(&field.input, |this, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.keep_lists(cx);
                }
            })
        }));
        Self {
            source: None,
            asking: false,
            options: BatchOptions::default(),
            hear: true,
            plan: None,
            ask: None,
            reveal_ask: Rc::default(),
            frame,
            goal,
            on_screen,
            sets: Vec::new(),
            set,
            voice,
            languages,
            soundtrack,
            parts,
            picked: None,
            naming: false,
            name,
            home: None,
            mark: None,
            masked,
            fillers,
            refused: None,
            dialog: None,
            said: None,
            made: Vec::new(),
            playing: None,
            stale: true,
            _changes: changes,
        }
    }

    /// The options without what is not there any more.
    fn kept(&self, bardo: &Bardo) -> Option<BatchOptions> {
        let sound = self.options.options.sound;
        let mut kept = bardo
            .still_there(self.options, self.home.and_then(|home| home.project))
            .map_err(|error| tracing::warn!("a narrator was not read: {error}"))
            .ok()?;
        // Of the source that is open, a person stays who they are.
        kept.options.sound.voice.speaker = sound.voice.speaker;
        Some(kept)
    }

    pub(super) fn stop_soundtrack(&self, cx: &mut App) {
        self.soundtrack.update(cx, |picker, _| picker.stop());
    }

    /// The pickers follow the interface language and what is chosen.
    pub(super) fn relabel(&mut self, bardo: &Entity<Bardo>, window: &mut Window, cx: &mut App) {
        fn fill<T: Clone + PartialEq + 'static>(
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
        self.stale = false;
        self.masked.show(WordList::Masked, bardo, window, cx);
        if let Some(home) = self.home {
            self.fillers
                .show(WordList::Fillers(home.language), bardo, window, cx);
        }
        let bardo = bardo.read(cx);
        let frames = HighlightFrame::ALL
            .map(|frame| Choice {
                value: frame,
                title: tr(bardo, Text::BatchFrame(frame)),
            })
            .to_vec();
        let goals = MakingGoal::ALL
            .map(|goal| Choice {
                value: goal,
                title: tr(bardo, Text::BatchGoalName(goal)),
            })
            .to_vec();
        let screens = OnScreenCredit::ALL
            .map(|choice| Choice {
                value: choice,
                title: tr(bardo, on_screen_name(choice)),
            })
            .to_vec();
        let sets = self
            .sets
            .iter()
            .map(|set| Choice {
                value: set.id,
                title: set.name.clone().into(),
            })
            .collect();
        let options = self.options;
        fill(
            &self.frame,
            frames,
            Some(&options.options.frame),
            window,
            cx,
        );
        fill(&self.goal, goals, Some(&options.goal), window, cx);
        let on_screen = options.options.places.on_screen;
        fill(&self.on_screen, screens, Some(&on_screen), window, cx);
        fill(&self.set, sets, self.picked.as_ref(), window, cx);
    }
}

impl HighlightsScreen {
    /// Another source is open, or none: its options and its videos.
    pub(super) fn show_batch(
        &mut self,
        source: Option<SourceVideoId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_results(window, cx);
        let batch = &mut self.batch;
        batch.source = source;
        batch.asking = false;
        batch.ask = None;
        batch.said = None;
        batch.naming = false;
        batch.plan = None;
        batch.made.clear();
        self.show_posting(source);
    }

    /// Asks again for the videos made, and for what the form would take.
    pub(super) fn load_batch(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.batch.source else {
            return;
        };
        match self.bardo.read(cx).made_videos(source) {
            Ok(made) => self.batch.made = made,
            Err(error) => tracing::warn!("the videos made of a source were not read: {error}"),
        }
        let videos: Vec<VideoProjectId> = self.batch.made.iter().map(|made| made.project).collect();
        self.load_posting(&videos, cx);
        if self.batch.asking {
            self.show_sound(cx);
        }
        self.plan_batch(cx);
        cx.notify();
    }

    /// Whether a video on the list is at work: its progress shows.
    pub(super) fn batch_moves(&self) -> bool {
        self.batch
            .made
            .iter()
            .any(|made| matches!(made.state, MadeState::Working(..) | MadeState::Waiting(_)))
    }

    /// Whether the form is open: a soundtrack composed for it may come.
    pub(super) fn batch_asks(&self) -> bool {
        self.batch.asking
    }

    /// The kept highlights that are no video yet.
    pub(super) fn batch_count(&self) -> usize {
        self.shown_highlights().map_or(0, |view| {
            view.highlights
                .iter()
                .filter(|highlight| highlight.state == HighlightState::Kept)
                .filter(|highlight| self.video_of(highlight.id).is_none())
                .count()
        })
    }

    fn plan_batch(&mut self, cx: &App) {
        self.batch.plan = self
            .batch
            .source
            .filter(|_| self.batch.asking && self.tab == SourceTab::Highlights)
            .map(|source| {
                self.bardo
                    .read(cx)
                    .batch_plan(source, &self.batch.options, self.batch.hear)
                    .map_err(|error| {
                        tracing::info!("no batch is offered: {error}");
                        error.message()
                    })
            });
    }

    fn change_batch(&mut self, change: impl FnOnce(&mut BatchOptions), cx: &mut Context<Self>) {
        change(&mut self.batch.options);
        self.batch.picked = None;
        self.batch.said = None;
        self.batch.ask = None;
        self.batch.stale = true;
        self.plan_batch(cx);
        cx.notify();
    }

    /// The sound as the options have it, with whose voice can be lent, who
    /// is heard and which soundtracks there are now.
    fn show_sound(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.batch.source else {
            return;
        };
        let sound = self.batch.options.options.sound;
        let mut captions = self.batch.options.options.language;
        let channels = (self.batch.home).map_or_else(Default::default, |home| home.language);
        let published = (self.bardo.read(cx))
            .language_to_offer(source, channels)
            .unwrap_or(channels);
        if captions.shown == TranslationShown::Off {
            captions.language = published;
        }
        let project = self.batch.home.and_then(|home| home.project);
        let bardo = self.bardo.read(cx);
        let narrators = bardo.voice_narrators(project).unwrap_or_else(|error| {
            tracing::warn!("the narrators were not read: {error}");
            Vec::new()
        });
        let narrators = (narrators.iter())
            .map(|persona| (persona.id, persona.details.name().to_owned()))
            .collect();
        let people = bardo.batch_people(source).unwrap_or_else(|error| {
            tracing::warn!("who is heard was not read: {error}");
            Vec::new()
        });
        let readers = bardo.part_narrators(project).unwrap_or_else(|error| {
            tracing::warn!("who can read was not read: {error}");
            Vec::new()
        });
        let length = bardo.batch_soundtrack_length(source).unwrap_or_default();
        let narration = self.batch.options.options.narration;
        let in_channel = self.batch.home.is_some_and(|home| home.channel.is_some());
        self.batch.parts.update(cx, |parts, cx| {
            parts.show(narration, &readers, in_channel, cx)
        });
        self.batch.voice.update(cx, |fields, cx| {
            fields.publish_in(published);
            fields.show(sound.voice, narrators, people, cx)
        });
        self.batch
            .languages
            .update(cx, |fields, cx| fields.show(captions, cx));
        let under = sound.soundtrack.map_or(Under::Nothing, Under::Track);
        self.batch
            .soundtrack
            .update(cx, |picker, cx| picker.show(under, project, length, cx));
    }

    /// Opens the form with the options its channel used last.
    fn ask_batch(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.batch.source else {
            return;
        };
        self.keep_words(cx);
        self.finding.stop_asking();
        let bardo = self.bardo.read(cx);
        let batch = &mut self.batch;
        match bardo.batch_options(source) {
            Ok(options) => batch.options = options,
            Err(error) => tracing::warn!("the last options were not read: {error}"),
        }
        batch.home = bardo.highlight_home(source).ok();
        batch.mark = (batch.home)
            .and_then(|home| home.channel)
            .and_then(|channel| mark_picture(bardo, channel));
        batch.refused = None;
        // They may have been changed in the editor meanwhile.
        batch.masked.forget();
        batch.fillers.forget();
        batch.stale = true;
        batch.asking = true;
        batch.ask = None;
        batch.said = None;
        batch.naming = false;
        batch.picked = None;
        batch.soundtrack.update(cx, |picker, cx| picker.start(cx));
        self.show_sound(cx);
        self.load_sets(cx);
        self.form_scroll.set_offset(Default::default());
        self.plan_batch(cx);
        cx.notify();
    }

    pub(super) fn close_batch(&mut self, cx: &mut Context<Self>) {
        self.batch.asking = false;
        self.batch.stop_soundtrack(cx);
        if matches!(&self.batch.ask, Some(asked) if asked.what == AskedFor::Start) {
            self.batch.ask = None;
        }
        cx.notify();
    }

    // Named options.

    fn load_sets(&mut self, cx: &App) {
        match self.bardo.read(cx).option_sets() {
            Ok(sets) => self.batch.sets = sets,
            Err(error) => {
                tracing::warn!("the saved options were not read: {error}");
                self.batch.said = Some((Tone::Danger, Text::BatchNoOptions));
            }
        }
        self.batch.stale = true;
    }

    fn take_set(&mut self, id: OptionSetId, cx: &mut Context<Self>) {
        let Some(set) = self.batch.sets.iter().find(|set| set.id == id) else {
            return;
        };
        self.batch.options = set.batch;
        self.batch.options.options.sound.voice.speaker = None;
        if let Some(kept) = self.batch.kept(self.bardo.read(cx)) {
            self.batch.options = kept;
        }
        (self.batch.soundtrack).update(cx, |picker, _| picker.forget_waiting());
        self.show_sound(cx);
        self.batch.picked = Some(id);
        self.batch.said = None;
        self.batch.ask = None;
        self.batch.stale = true;
        self.plan_batch(cx);
        cx.notify();
    }

    fn save_set(&mut self, cx: &mut Context<Self>) {
        // They would be kept without the soundtrack the form shows.
        if self.batch.soundtrack.read(cx).unsettled(cx).is_some() {
            return;
        }
        let name = self.batch.name.read(cx).value();
        let saved = self
            .bardo
            .read(cx)
            .save_option_set(&name, &self.batch.options);
        match saved {
            Ok(id) => {
                self.batch.naming = false;
                self.batch.said = Some((Tone::Success, Text::BatchSetSaved));
                self.load_sets(cx);
                self.batch.picked = Some(id);
            }
            Err(error) => self.batch.said = Some((Tone::Danger, error.message())),
        }
        cx.notify();
    }

    fn delete_set(&mut self, id: OptionSetId, cx: &mut Context<Self>) {
        self.batch.said = None;
        if let Err(error) = self.bardo.read(cx).delete_option_set(id) {
            tracing::warn!("the saved options were not deleted: {error}");
            self.batch.said = Some((Tone::Danger, Text::HighlightNotSaved));
        }
        self.batch.picked = None;
        self.load_sets(cx);
        cx.notify();
    }

    // Text and rhythm.

    /// Keeps the lists of words as typed.
    fn keep_lists(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let batch = &mut self.batch;
        let kept = [batch.masked.keep(bardo, cx), batch.fillers.keep(bardo, cx)];
        if kept.iter().any(|kept| *kept != Ok(None)) {
            batch.refused = [Kept::Masked, Kept::Fillers]
                .into_iter()
                .zip(kept)
                .find_map(|(what, kept)| Some((what, kept.err()?)));
            batch.stale = true;
            cx.notify();
        }
    }

    fn restore_fillers(&mut self, cx: &mut Context<Self>) {
        let kept = self.batch.fillers.restore(self.bardo.read(cx));
        self.batch.refused = kept.err().map(|text| (Kept::Fillers, text));
        self.batch.stale = true;
        cx.notify();
    }

    /// Asks for the picture that is the channel's mark from now on.
    fn choose_mark(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.batch.home.and_then(|home| home.channel) else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::TouchesMarkChoose)),
        });
        self.batch.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.batch.dialog = None;
                let bardo = this.bardo.read(cx);
                match chosen {
                    Ok(Ok(Some(paths))) => {
                        let set = paths
                            .first()
                            .map(|path| bardo.set_channel_mark(channel, path));
                        this.batch.refused = set
                            .and_then(Result::err)
                            .map(|error| (Kept::Mark, error.message()));
                        if this.batch.home.and_then(|home| home.channel) == Some(channel) {
                            this.batch.mark = mark_picture(bardo, channel);
                        }
                    }
                    Ok(Err(_)) => this.batch.refused = Some((Kept::Mark, Text::FileDialogFailed)),
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn remove_mark(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.batch.home.and_then(|home| home.channel) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        self.batch.refused = bardo.remove_channel_mark(channel).err().map(|error| {
            tracing::warn!("a channel's mark was not removed: {error}");
            (Kept::Mark, Text::TouchesNotSaved)
        });
        self.batch.mark = mark_picture(bardo, channel);
        cx.notify();
    }

    /// The groups of the form for what goes over the picture and for what is
    /// left out of the cut.
    fn touch_groups(&self, cx: &Context<Self>) -> [FormGroup; 3] {
        let bardo = self.bardo.read(cx);
        let batch = &self.batch;
        let touches = batch.options.options.touches;
        let tick = |id: &'static str, name: Text, on: bool, set: fn(&mut TouchChoice, bool)| {
            kit::checkbox(id, tr(bardo, name), on).on_click(cx.listener(
                move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.change_batch(|batch| set(&mut batch.options.touches, on), cx);
                },
            ))
        };
        let note = |text: Text| kit::note_said(text, bardo, cx).into_any_element();
        let opening = kit::segmented(
            "batch-opening",
            OpeningLine::ALL.map(|choice| tr(bardo, Text::TouchesOpeningChoice(choice))),
            OpeningLine::ALL
                .into_iter()
                .position(|choice| choice == touches.opening),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(choice) = OpeningLine::ALL.get(*picked).copied() {
                    this.change_batch(|batch| batch.options.touches.opening = choice, cx);
                }
            }),
            cx,
        );
        let mut text = FormGroup::new(tr(bardo, Text::TouchesText))
            .field(FormField::new(tr(bardo, Text::TouchesOpening), opening).wide())
            .field(
                FormField::unlabeled(tick(
                    "batch-progress-bar",
                    Text::TouchesProgressBar,
                    touches.progress_bar,
                    |touches, on| touches.progress_bar = on,
                ))
                .after([note(Text::TouchesProgressBarHint)])
                .wide(),
            );
        let has_channel = batch.home.is_some_and(|home| home.channel.is_some());
        if has_channel {
            let mut mark = FormField::unlabeled(tick(
                "batch-mark",
                Text::TouchesMark,
                touches.mark,
                |touches, on| touches.mark = on,
            ))
            .wide();
            if touches.mark {
                mark = mark
                    .after([self.mark_picker(cx)])
                    .after(self.not_kept(Kept::Mark, cx));
            }
            text = text.field(mark).field(
                FormField::unlabeled(tick(
                    "batch-end-card",
                    Text::TouchesEndCard,
                    touches.end_card,
                    |touches, on| touches.end_card = on,
                ))
                .after([note(Text::TouchesEndCardHint)])
                .after((touches.mark || touches.end_card).then(|| note(Text::TouchesTikTok)))
                .wide(),
            );
        } else {
            text = text.body(note(Text::TouchesNoChannel));
        }
        let mut masks = FormField::unlabeled(tick(
            "batch-masks",
            Text::TouchesMasks,
            touches.masks,
            |touches, on| touches.masks = on,
        ))
        .after([note(Text::TouchesMasksHint)])
        .wide();
        if touches.masks {
            masks = masks
                .after([self.list_field(&batch.masked, None, cx)])
                .after(self.not_kept(Kept::Masked, cx));
        }
        text = text.field(masks);

        let mut fillers = FormField::unlabeled(tick(
            "batch-fillers",
            Text::TouchesFillers,
            touches.fillers,
            |touches, on| touches.fillers = on,
        ))
        .after([note(Text::TouchesFillersHint)])
        .wide();
        if touches.fillers
            && let Some(home) = batch.home
        {
            fillers = fillers
                .after([self.list_field(&batch.fillers, Some(home.language), cx)])
                .after(self.not_kept(Kept::Fillers, cx));
        }
        let rhythm = FormGroup::new(tr(bardo, Text::TouchesRhythm))
            .field(
                FormField::unlabeled(tick(
                    "batch-pauses",
                    Text::TouchesPauses,
                    touches.pauses,
                    |touches, on| touches.pauses = on,
                ))
                .after([note(Text::TouchesPausesHint)])
                .wide(),
            )
            .field(fillers)
            .field(
                FormField::unlabeled(tick(
                    "batch-strongest",
                    Text::TouchesStrongest,
                    touches.strongest,
                    |touches, on| touches.strongest = on,
                ))
                .after([note(Text::TouchesStrongestHint)])
                .wide(),
            );
        let options = &batch.options.options;
        // Only a tall video that follows who speaks has windows.
        let windows =
            options.format != VideoFormat::Long && options.frame == HighlightFrame::Follow;
        let framing = FormGroup::new(tr(bardo, Text::TouchesFrame))
            .fields(windows.then(|| {
                FormField::unlabeled(tick(
                    "batch-two-windows",
                    Text::TouchesTwoWindows,
                    touches.two_windows,
                    |touches, on| touches.two_windows = on,
                ))
                .after([note(Text::TouchesTwoWindowsHint)])
                .wide()
            }))
            .field(
                FormField::unlabeled(tick(
                    "batch-closer",
                    Text::TouchesCloser,
                    touches.closer,
                    |touches, on| touches.closer = on,
                ))
                .after([note(Text::TouchesCloserHint)])
                .wide(),
            );
        [text, rhythm, framing]
    }

    /// Why `what` was not kept, to go under it.
    fn not_kept(&self, what: Kept, cx: &Context<Self>) -> Option<AnyElement> {
        let (_, text) = self.batch.refused.filter(|(refused, _)| *refused == what)?;
        let notice = kit::said(Tone::Danger, text, self.bardo.read(cx), cx);
        Some(notice.into_any_element())
    }

    /// The channel's mark, choosing it and removing it.
    fn mark_picker(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mark = self.batch.mark.clone();
        let has = mark.is_some();
        let choose = if has {
            Text::TouchesMarkChange
        } else {
            Text::TouchesMarkChoose
        };
        v_flex()
            .gap_2()
            .children((!has).then(|| kit::field_note(tr(bardo, Text::TouchesMarkNone), cx)))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .children(mark.map(|mark| {
                        kit::well(cx).p_1().child(
                            img(mark)
                                .size(kit::scaled(MARK))
                                .object_fit(ObjectFit::Contain),
                        )
                    }))
                    .child(
                        kit::button("choose-mark", tr(bardo, choose), kit::Rank::Secondary)
                            .disabled(self.batch.dialog.is_some())
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.choose_mark(cx)),
                            ),
                    )
                    .children(has.then(|| {
                        kit::icon_button(
                            "remove-mark",
                            Lucide::Trash,
                            tr(bardo, Text::TouchesMarkRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove_mark(cx)))
                    })),
            )
            .into_any_element()
    }

    /// A list of words, to be changed: of fillers in `language`, or of the
    /// words to cover.
    fn list_field(
        &self,
        field: &WordField,
        language: Option<ContentLanguage>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let name = match language {
            Some(language) => bardo.text_with(
                Text::TouchesFillersList,
                &[("language", &bardo.text(Text::ContentLanguageName(language)))],
            ),
            None => bardo.text(Text::TouchesMasksList).into_owned(),
        };
        let restore = (language.is_some() && field.changed).then(|| {
            h_flex().child(
                kit::link("restore-fillers", tr(bardo, Text::TouchesListRestore))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.restore_fillers(cx))),
            )
        });
        v_flex()
            .gap_1()
            .child(kit::field_note(name.clone(), cx))
            .child(kit::input(&field.input).called(name))
            .children(field.is_empty().then(|| {
                kit::field_note(
                    tr(
                        bardo,
                        match language {
                            Some(_) => Text::TouchesFillersEmpty,
                            None => Text::TouchesMasksEmpty,
                        },
                    ),
                    cx,
                )
            }))
            .child(kit::field_note(tr(bardo, Text::TouchesListHint), cx))
            .children(restore)
            .into_any_element()
    }

    // Making.

    fn start_batch(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        if self.batch.soundtrack.read(cx).unsettled(cx).is_some() {
            return;
        }
        // What is still being typed counts.
        self.keep_lists(cx);
        let Some(source) = self.batch.source else {
            return;
        };
        let started =
            self.bardo
                .read(cx)
                .start_batch(source, &self.batch.options, self.batch.hear, consent);
        self.batch.ask = None;
        match started {
            Ok(_) => {
                self.batch.asking = false;
                self.batch.stop_soundtrack(cx);
                self.form_scroll.set_offset(Default::default());
                cx.emit(BatchesMoved);
            }
            Err(HighlightError::OverBudget(estimate)) => {
                self.batch.ask = Some(Asked {
                    estimate,
                    what: AskedFor::Start,
                });
                self.batch.reveal_ask.set(true);
            }
            Err(error) => {
                tracing::info!("no batch started: {error}");
                self.finding.say(error.message());
                self.form_scroll.set_offset(Default::default());
            }
        }
        self.load_finding(cx);
    }

    fn go_on_with(&mut self, what: AskedFor, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(source) = self.batch.source else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let went = match what {
            AskedFor::Start => return self.start_batch(consent, cx),
            AskedFor::GoOn(video) => bardo.continue_batch(video, consent),
            AskedFor::AllGoOn => bardo.continue_batches(source, consent),
        };
        self.batch.ask = None;
        match went {
            Ok(()) => {}
            Err(HighlightError::OverBudget(estimate)) => {
                self.batch.ask = Some(Asked { estimate, what });
                self.batch.reveal_ask.set(true);
            }
            Err(error) => {
                tracing::info!("a batch did not go on: {error}");
                self.finding.say(error.message());
                self.form_scroll.set_offset(Default::default());
            }
        }
        cx.emit(BatchesMoved);
        self.load_batch(cx);
    }

    fn stop_batch(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.batch.source else {
            return;
        };
        if let Err(error) = self.bardo.read(cx).stop_batches(source) {
            tracing::warn!("a batch was not stopped: {error}");
            self.finding.say(error.message());
        }
        self.load_batch(cx);
    }

    fn mark_watched(&mut self, videos: &[VideoProjectId], cx: &mut Context<Self>) {
        for video in videos {
            if let Err(error) = self.bardo.read(cx).set_to_watch(*video, false) {
                tracing::warn!("a video was not marked as watched: {error}");
            }
        }
        self.load_batch(cx);
    }

    // Playing.

    /// Plays these one after the other, from the one at `at`.
    fn play_results(
        &mut self,
        queue: Vec<VideoProjectId>,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_playing(cx);
        self.close_results(window, cx);
        // One that does not play leaves the ones after it to.
        for at in at..queue.len() {
            match self.bardo.read(cx).result_player(queue[at]) {
                Ok(mut held) => {
                    held.player.play_from(held.range.start);
                    let (seek, moved) = Self::result_seek(held.range.length(), window, cx);
                    self.batch.playing = Some(Playing {
                        held,
                        frame: None,
                        queue,
                        at,
                        leaving: false,
                        seek,
                        seeking: false,
                        _moved: moved,
                    });
                    break;
                }
                Err(error) => {
                    tracing::info!("a video made does not play: {error}");
                    self.finding.say(error.message());
                    self.form_scroll.set_offset(Default::default());
                }
            }
        }
        cx.notify();
    }

    /// The seek line of a video `length` long, from its own start.
    fn result_seek(
        length: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<SliderState>, Subscription) {
        let seek = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(length.as_secs_f32().max(0.1))
                .step(0.1)
        });
        let moved = cx.subscribe_in(&seek, window, |this, _, event, _, cx| {
            let Some(playing) = this.batch.playing.as_mut() else {
                return;
            };
            match event {
                SliderEvent::Change(_) => playing.seeking = true,
                SliderEvent::Release(value) => {
                    playing.seeking = false;
                    let at = Duration::from_secs_f32(value.start().max(0.));
                    let range = playing.held.range;
                    playing.held.player.play_from(range.start + at);
                }
            }
            cx.notify();
        });
        (seek, moved)
    }

    /// Frees the results' player with its picture.
    pub(super) fn close_results(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(playing) = self.batch.playing.take()
            && let Some(frame) = playing.frame
        {
            cx.drop_image(frame, Some(window));
        }
    }

    /// Stops the sound when nobody sees the player any more.
    pub(super) fn stop_results(&mut self) {
        if let Some(playing) = self.batch.playing.as_mut() {
            playing.held.player.stop();
        }
    }

    /// Gives the foot back to the source's player.
    pub(super) fn leave_results(&mut self) {
        self.stop_results();
        if let Some(playing) = self.batch.playing.as_mut() {
            playing.leaving = true;
        }
    }

    fn toggle_results(&mut self, cx: &mut Context<Self>) {
        if let Some(Playing { held, .. }) = self.batch.playing.as_mut() {
            if held.player.is_playing() {
                held.player.stop();
            } else if held.player.position() >= held.range.end {
                held.player.play_from(held.range.start);
            } else {
                held.player.resume();
            }
        }
        cx.notify();
    }

    /// Moves the player on; a video that reached its end is watched, and
    /// the next one starts.
    pub(super) fn advance_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(playing) = self.batch.playing.as_mut() else {
            return;
        };
        if playing.leaving {
            self.close_results(window, cx);
            return;
        }
        if !playing.held.player.needs_ticks() {
            return;
        }
        if let Some(frame) = playing.held.player.tick(Instant::now()) {
            let size = frame.size;
            // RenderImage holds BGRA in an RGBA-typed buffer; no swizzle.
            if let Some(buffer) = image::RgbaImage::from_raw(size.width, size.height, frame.bgra) {
                let next = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                if let Some(old) = playing.frame.replace(next) {
                    cx.drop_image(old, Some(window));
                }
            }
        }
        let (position, range) = (playing.held.player.position(), playing.held.range);
        if !playing.seeking {
            let at = position.saturating_sub(range.start).as_secs_f32();
            playing
                .seek
                .update(cx, |seek, cx| seek.set_value(at, window, cx));
        }
        if !playing.seeking && position >= range.end {
            playing.held.player.stop();
            let rendered = playing.held.played == Played::Render;
            let (video, next, queue) = (playing.video(), playing.at + 1, playing.queue.clone());
            // Of one still being made only the filmed part was seen.
            let whole = rendered
                || self
                    .batch
                    .made
                    .iter()
                    .any(|made| made.project == video && has_arrived(made));
            if whole {
                self.mark_watched(&[video], cx);
            }
            if next < queue.len() {
                self.play_results(queue, next, window, cx);
            }
        }
        // Asked for after this frame: one asked for while it is drawn is
        // dropped when nothing else changed.
        window.request_animation_frame();
    }

    // Drawing.

    /// The form that asks for all of them is open.
    pub(super) fn asks_batch(&self) -> bool {
        self.batch.asking
    }

    /// *Make N highlights…*, while there are any and the form is closed.
    pub(super) fn batch_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.batch_count();
        if count == 0 || self.batch.asking {
            return None;
        }
        let text = if count == 1 {
            Text::BatchOne
        } else {
            Text::BatchMany
        };
        let says = self
            .bardo
            .read(cx)
            .text_with(text, &[("count", &count.to_string())]);
        // Keeping goes on while there are suggestions to go through.
        let left = self
            .shown_highlights()
            .is_some_and(|view| view.count(HighlightState::Suggested) > 0);
        let button = kit::button(
            "make-highlights",
            says,
            kit::lead_if(!left, kit::Lead::NextStep),
        )
        .taking_focus(&self.finding.next.make)
        .disabled(self.is_missing())
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            if this.awaits_file() {
                this.say_file_needed(cx);
            } else {
                this.ask_batch(cx);
            }
        }));
        Some(kit::anchor(TourAnchor::Control(Control::SourceBatch), button).into_any_element())
    }

    pub(super) fn batch_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.batch_button(cx)
            .map(|button| h_flex().child(button).into_any_element())
    }

    /// The form that asks for all of them, while it is open.
    pub(super) fn batch_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Form> {
        if !self.batch.asking || self.batch_count() == 0 {
            return None;
        }
        if self.batch.stale {
            let bardo = self.bardo.clone();
            self.batch.relabel(&bardo, window, cx);
        }
        let sets = self.sets_field(cx);
        let [text, rhythm, framing] = self.touch_groups(cx);
        let sound = FormGroup::new(tr(self.bardo.read(cx), Text::SoundTitle))
            .body(self.batch.voice.clone())
            .body(self.batch.soundtrack.clone());
        // Hidden, captions have no language.
        let languages = self.batch.options.options.captions.then(|| {
            FormGroup::new(tr(self.bardo.read(cx), Text::CaptionsTitle))
                .body(self.batch.languages.clone())
                .anchor(TourAnchor::Control(Control::BatchLanguages))
        });
        let parts =
            FormGroup::new(tr(self.bardo.read(cx), Text::PartTitle)).body(self.batch.parts.clone());
        let touches = [
            text.anchor(TourAnchor::Control(Control::BatchTouches)),
            rhythm,
            framing,
            parts.anchor(TourAnchor::Control(Control::BatchParts)),
            sound.anchor(TourAnchor::Control(Control::BatchSound)),
        ];
        let bardo = self.bardo.read(cx);
        let batch = &self.batch;
        let options = batch.options.options;
        let shape = kit::segmented(
            "batch-shape",
            [Text::BatchShapeTall, Text::BatchShapeWide].map(|text| tr(bardo, text)),
            VideoFormat::ALL
                .into_iter()
                .position(|format| format == options.format),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(format) = VideoFormat::ALL.get(*picked).copied() {
                    this.change_batch(|batch| batch.options.format = format, cx);
                }
            }),
            cx,
        );
        let tick = |id: &'static str, text: Text, on: bool, set: fn(&mut BatchOptions, bool)| {
            kit::checkbox(id, tr(bardo, text), on).on_click(cx.listener(
                move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.change_batch(|batch| set(batch, on), cx);
                },
            ))
        };
        let captions = tick(
            "batch-captions",
            Text::BatchCaptions,
            options.captions,
            |batch, on| batch.options.captions = on,
        );
        let in_text = tick(
            "batch-credit-text",
            Text::HighlightVideoInText,
            options.places.in_text,
            |batch, on| batch.options.places.in_text = on,
        );
        let card = tick(
            "batch-credit-card",
            Text::HighlightVideoCard,
            options.places.card,
            |batch, on| batch.options.places.card = on,
        );
        // With none saved there is nothing to pick, only these to save.
        let (first, last) = if batch.sets.is_empty() {
            (None, Some(sets))
        } else {
            (Some(sets), None)
        };
        let group = FormGroup::unnamed()
            .fields(first)
            .field(
                FormField::new(tr(bardo, Text::BatchGoal), kit::select(&batch.goal))
                    .after([kit::field_note(
                        tr(bardo, Text::BatchGoalHint(batch.options.goal)),
                        cx,
                    )])
                    .wide(),
            )
            .field(FormField::new(tr(bardo, Text::BatchShape), shape))
            // A wide video is not cropped: there is nothing to choose.
            .fields((options.format != VideoFormat::Long).then(|| {
                FormField::new(tr(bardo, Text::BatchFrameLabel), kit::select(&batch.frame))
            }))
            .field(FormField::new(
                tr(bardo, Text::HighlightVideoOnScreen),
                kit::select(&batch.on_screen),
            ))
            .field(FormField::new(
                tr(bardo, Text::BatchCredit),
                v_flex().gap_1().child(in_text).child(card),
            ))
            .field(FormField::unlabeled(captions).wide());
        let mut heading = FormHeading::new(tr(bardo, Text::BatchTitle));
        heading.marks.push(
            guide::info(
                bardo,
                "batch-info",
                tr(bardo, Text::BatchHint),
                guide::refs::HIGHLIGHTS_BATCH,
            )
            .into_any_element(),
        );
        Some(Form {
            heading: Some(heading),
            notices: Vec::new(),
            groups: std::iter::once(group.anchor(TourAnchor::Control(Control::SourceBatch)))
                .chain(touches)
                .chain(languages)
                // They save what every group above says.
                .chain(last.map(|sets| FormGroup::unnamed().field(sets)))
                .collect(),
        })
    }

    /// The options saved under a name: picking them, saving these, and
    /// deleting the picked ones.
    fn sets_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let batch = &self.batch;
        // The notice over the start button says why.
        let held = batch.soundtrack.read(cx).unsettled(cx).is_some();
        let save = |id: &'static str, text: Text| {
            kit::button(id, tr(bardo, text), kit::Rank::Secondary).disabled(held)
        };
        let control = if batch.naming {
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w(kit::scaled(140.))
                        .child(kit::input(&batch.name)),
                )
                .child(
                    save("save-options", Text::BatchSetSave)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_set(cx))),
                )
                .child(
                    kit::button(
                        "cancel-options",
                        tr(bardo, Text::SourceCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.batch.naming = false;
                        this.batch.said = None;
                        cx.notify();
                    })),
                )
        } else {
            let pick = (!batch.sets.is_empty()).then(|| {
                div()
                    .flex_1()
                    .min_w(kit::scaled(140.))
                    .child(kit::with_label(
                        tr(bardo, Text::BatchSets),
                        kit::select(&batch.set).placeholder(tr(bardo, Text::BatchSetsPick)),
                    ))
            });
            let delete = batch.picked.map(|id| {
                kit::icon_button(
                    "delete-options",
                    Lucide::Trash,
                    tr(bardo, Text::BatchSetDelete),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.delete_set(id, cx)))
            });
            h_flex()
                .flex_wrap()
                .gap_2()
                .children(pick)
                .children(delete)
                .child(
                    save("name-options", Text::BatchSetSaveAs).on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.batch.naming = true;
                            this.batch.said = None;
                            let name = this
                                .batch
                                .picked
                                .and_then(|id| this.batch.sets.iter().find(|set| set.id == id))
                                .map(|set| set.name.clone())
                                .unwrap_or_default();
                            this.batch.name.update(cx, |input, cx| {
                                input.set_value(name, window, cx);
                                input.focus(window, cx);
                            });
                            cx.notify();
                        },
                    )),
                )
        };
        let label = if batch.naming {
            Text::BatchSetName
        } else {
            Text::BatchSets
        };
        let mut field = if batch.sets.is_empty() && !batch.naming {
            FormField::unlabeled(control)
        } else {
            FormField::new(tr(bardo, label), control)
        }
        .wide();
        match batch.said {
            Some((Tone::Danger, text)) => field = field.error(Some(tr(bardo, text))),
            Some((_, text)) => field = field.after([kit::note_said(text, bardo, cx)]),
            None if batch.naming => {
                field = field.after([kit::field_note(tr(bardo, Text::BatchSetNameHint), cx)])
            }
            None => {}
        }
        field
    }

    /// What the batch sends, costs and fills, and the one way to start it.
    pub(super) fn batch_offer(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ask = self.batch_ask(cx, |what| what == AskedFor::Start);
        let bardo = self.bardo.read(cx);
        let batch = &self.batch;
        let start = |count: usize, ready: bool, price: Option<Price>| {
            let says = if count == 1 {
                Text::BatchStartOne
            } else {
                Text::BatchStartMany
            };
            kit::paid(
                "start-batch",
                bardo.text_with(says, &[("count", &count.to_string())]),
                kit::lead_if(ready, kit::Lead::Decision),
                price,
            )
            .disabled(!ready)
        };
        let plan = match &batch.plan {
            Some(Ok(plan)) => plan,
            // The button keeps its place while the form asks for something.
            Some(Err(problem)) => {
                return vec![
                    v_flex()
                        .gap_3()
                        .child(kit::said(Tone::Warning, *problem, bardo, cx))
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .child(start(self.batch_count(), false, None))
                                .child(self.batch_close(cx)),
                        )
                        .into_any_element(),
                ];
            }
            None => return Vec::new(),
        };
        let hear = (!plan.unread.is_zero()).then(|| {
            let length = bardo.clock(plan.unread.as_millis().div_ceil(1000) as u64);
            let provider = bardo.text(Text::ProviderName(plan.provider.provider()));
            v_flex()
                .gap_1()
                .child(
                    kit::checkbox("batch-hear", tr(bardo, Text::BatchHear), batch.hear).on_click(
                        cx.listener(|this, on: &bool, _, cx| {
                            this.batch.hear = *on;
                            this.batch.ask = None;
                            this.plan_batch(cx);
                            cx.notify();
                        }),
                    ),
                )
                .child(kit::field_note(
                    bardo.text_with(
                        Text::BatchHearHint,
                        &[("length", &length), ("provider", &provider)],
                    ),
                    cx,
                ))
        });
        let voices = (!plan.voices.is_zero()).then(|| {
            let length = bardo.clock(plan.voices.as_millis().div_ceil(1000) as u64);
            let provider = bardo.text(Text::ProviderName(Provider::ElevenLabs));
            let cost = &plan.voices_cost;
            let dubs = batch.options.options.sound.voice.treatment == VoiceTreatment::Dub;
            let says = if cost.is_partial() {
                bardo.text_with(
                    Text::SoundSends,
                    &[("length", &length), ("provider", &provider)],
                )
            } else {
                bardo.text_with(
                    if dubs {
                        Text::BatchDubsSend
                    } else {
                        Text::BatchVoicesSend
                    },
                    &[
                        ("length", &length),
                        ("provider", &provider),
                        ("cost", &bardo.money(cost.total())),
                    ],
                )
            };
            // The price of a dub stands out from the rest, but not beside a
            // key that has to be saved first.
            if dubs && plan.missing_keys.is_empty() {
                kit::notice(Tone::Warning, says, cx)
            } else {
                kit::field_note(says, cx)
            }
        });
        let captions = (!plan.captions_cost.total().is_zero() || plan.captions_cost.is_partial())
            .then(|| {
                let _writing = bardo_app::writing_with(plan.writer.clone());
                let cost = &plan.captions_cost;
                let says = if cost.is_partial() {
                    bardo.text(Text::BatchCaptionsSendUnpriced).into_owned()
                } else {
                    bardo.text_with(
                        Text::BatchCaptionsSend,
                        &[("cost", &bardo.money(cost.total()))],
                    )
                };
                kit::field_note(says, cx)
            });
        let narration = plan.narrator.as_ref().map(|narrator| {
            let _writing = bardo_app::writing_with(plan.writer.clone());
            let provider = narrator.details.voice().provider();
            let provider = bardo.text(Text::ProviderName(provider));
            let cost = &plan.narration_cost;
            let says = if cost.is_partial() {
                bardo.text_with(
                    Text::BatchNarrationSendsUnpriced,
                    &[("provider", &provider)],
                )
            } else {
                bardo.text_with(
                    Text::BatchNarrationSends,
                    &[
                        ("provider", &provider),
                        ("cost", &bardo.money(cost.total())),
                    ],
                )
            };
            kit::field_note(says, cx)
        });
        let posts = batch.options.goal.writes_posts().then(|| {
            let _writing = bardo_app::writing_with(plan.writer.clone());
            kit::field_note(tr(bardo, Text::BatchPostsSend), cx)
        });
        let size = bardo.size_text(plan.disk);
        let free = plan.free.map(|free| bardo.size_text(free));
        let room = |text: Text| {
            let free = free.as_deref().unwrap_or_default();
            bardo.text_with(text, &[("size", &size), ("free", free)])
        };
        let disk = if plan.short_of_disk() {
            kit::notice(Tone::Warning, room(Text::BatchDiskShort), cx)
        } else if free.is_some() {
            kit::field_note(room(Text::BatchDisk), cx)
        } else {
            kit::field_note(room(Text::BatchDiskAlone), cx)
        };
        let missing: Vec<AnyElement> = plan
            .missing_keys
            .iter()
            .map(|(step, provider)| {
                let name = bardo.text(Text::ProviderName(*provider));
                let text = match step {
                    MakingStep::Cut => Text::BatchNoKeyToHear,
                    MakingStep::Voice => Text::BatchNoKeyForVoice,
                    MakingStep::Narration => Text::BatchNoKeyForNarration,
                    MakingStep::Captions => Text::BatchNoKeyForCaptions,
                    MakingStep::Render | MakingStep::Posts => Text::BatchNoKeyForPosts,
                };
                let says = bardo.text_with(text, &[("provider", &name)]);
                kit::said_key(Tone::Warning, *provider, says, bardo, cx).into_any_element()
            })
            .collect();
        let held = !missing.is_empty();
        let unsettled = batch.soundtrack.read(cx).unsettled(cx);
        let ready = !held && unsettled.is_none() && ask.is_none() && !self.is_missing();
        let unsettled = unsettled.map(|why| kit::said(Tone::Warning, why.says(), bardo, cx));
        let start = start(
            plan.highlights.len(),
            ready,
            usual_price(bardo, &plan.estimate),
        )
        .on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| this.start_batch(BudgetConsent::Ask, cx)),
        );
        let cost = review_cost(bardo, &plan.estimate, Text::EstimateCost, cx)
            .unwrap_or_else(|| kit::field_note(tr(bardo, Text::BatchFree), cx).into_any_element());
        // A question has its own two buttons.
        let start = ask.is_none().then(|| {
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(start.beside(self.batch_close(cx)))
        });
        vec![
            v_flex()
                .gap_3()
                .children(hear)
                .child(
                    v_flex()
                        .gap_1()
                        .children(voices)
                        .children(narration)
                        .children(captions)
                        .children(posts)
                        .child(disk)
                        .child(cost),
                )
                // What is missing, next to the button it holds back.
                .children(missing)
                .children(unsettled)
                .children(ask)
                .children(start)
                .into_any_element(),
        ]
    }

    fn batch_close(&self, cx: &mut Context<Self>) -> Button {
        kit::button(
            "close-batch",
            tr(self.bardo.read(cx), Text::SourceCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_batch(cx)))
    }

    /// What would pass a budget, when it is of the kind asked for.
    fn batch_ask(
        &self,
        cx: &mut Context<Self>,
        of: impl Fn(AskedFor) -> bool,
    ) -> Option<AnyElement> {
        let asked = self.batch.ask.as_ref().filter(|asked| of(asked.what))?;
        let what = asked.what;
        let question = budget_question(
            "batch-budget",
            self.bardo.read(cx),
            &asked.estimate,
            cx,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.go_on_with(what, BudgetConsent::Confirmed, cx)
            }),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.batch.ask = None;
                cx.notify();
            }),
        );
        Some(
            div()
                .relative()
                .child(question)
                .child(kit::reveal_once(
                    Rc::clone(&self.batch.reveal_ask),
                    Some(&self.form_scroll),
                ))
                .into_any_element(),
        )
    }

    /// The videos made, side by side.
    pub(super) fn results(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let made = &self.batch.made;
        if made.is_empty() {
            return None;
        }
        let ask = self.batch_ask(cx, |what| what == AskedFor::AllGoOn);
        let bardo = self.bardo.read(cx);
        let narrow = is_narrow(window);
        let done = made.iter().filter(|made| has_arrived(made)).count();
        let stopped = made
            .iter()
            .filter(|made| match made.state {
                MadeState::Halted(halt) => halt != MakingHalt::TextToRead,
                _ => false,
            })
            .count();
        let goes_on = made.iter().any(is_under_way);
        let halted = made.iter().filter(|made| made.can_go_on).count();
        let playable: Vec<VideoProjectId> = made
            .iter()
            .filter(|made| made.plays)
            .map(|made| made.project)
            .collect();
        let to_watch: Vec<VideoProjectId> = made
            .iter()
            .filter(|made| made.plays && made.to_watch && !is_under_way(made))
            .map(|made| made.project)
            .collect();
        let to_watch_left = to_watch.len();
        let several = playable.len() > 1;
        // With nothing left to make, watching comes next.
        let next = !goes_on && !to_watch.is_empty() && self.batch_count() == 0;
        let some = !to_watch.is_empty() && to_watch.len() < playable.len();
        let queue = if some { to_watch.clone() } else { playable };
        let says = if some {
            Text::BatchPlayToWatch
        } else {
            Text::BatchPlayAll
        };
        // One alone is played from its own tile.
        let play = several.then(|| {
            kit::button(
                "play-results",
                tr(bardo, says),
                kit::lead_if(next, kit::Lead::NextStep),
            )
            .icon(IconName::Play)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.play_results(queue.clone(), 0, window, cx)
            }))
        });
        let watched = (to_watch.len() > 1).then(|| {
            kit::link("watch-results", tr(bardo, Text::BatchWatchAll)).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_watched(&to_watch, cx)),
            )
        });
        let again = (halted > 1 && ask.is_none()).then(|| {
            kit::button(
                "continue-results",
                tr(bardo, Text::BatchAllAgain),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.go_on_with(AskedFor::AllGoOn, BudgetConsent::Ask, cx)
            }))
        });
        let stop = goes_on.then(|| {
            kit::button("stop-results", tr(bardo, Text::BatchStop), kit::Rank::Quiet)
                .tooltip(tr(bardo, Text::BatchStopHint))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_batch(cx)))
        });
        let count = kit::field_note(
            bardo.text_with(
                match stopped {
                    0 => Text::BatchDoneCount,
                    1 => Text::BatchDoneStoppedOne,
                    _ => Text::BatchDoneStoppedMany,
                },
                &[
                    ("done", &done.to_string()),
                    ("count", &made.len().to_string()),
                    ("stopped", &stopped.to_string()),
                ],
            ),
            cx,
        );
        let heading = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::BatchResults)))
            .child(guide::info(
                bardo,
                "results-info",
                tr(bardo, Text::BatchResultsHint),
                guide::refs::HIGHLIGHTS_RESULTS,
            ))
            .child(count.flex_none());
        // Posting comes next once there is nothing left to make or watch.
        let posts = (done > 0).then(|| {
            self.posting_way(
                !goes_on && to_watch_left == 0 && self.batch_count() == 0,
                cx,
            )
        });
        let ways = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .children(play)
            .children(posts.flatten())
            .children(again)
            .children(stop)
            .children(watched);
        let tiles = made
            .iter()
            .enumerate()
            .map(|(ix, made)| self.result_tile(ix, made, cx))
            .collect::<Vec<_>>();
        let tiles = div()
            .grid()
            .grid_cols(match layout::record_cards(RESULT_LEAST, cx) {
                Some(columns) => columns,
                None if narrow => 1,
                None => 2,
            })
            .gap_2()
            .children(tiles);
        Some(
            kit::anchor(
                TourAnchor::Control(Control::SourceResults),
                v_flex()
                    .gap_2()
                    .child(heading)
                    .child(ways)
                    .children(self.posting_said(cx))
                    .children(ask)
                    .child(tiles),
            )
            .into_any_element(),
        )
    }

    /// A video made: its picture, how it stands, and what can be done.
    fn result_tile(&self, ix: usize, made: &MadeVideo, cx: &mut Context<Self>) -> AnyElement {
        let video = made.project;
        let ask = self.batch_ask(cx, |what| what == AskedFor::GoOn(video));
        let bardo = self.bardo.read(cx);
        let path = self
            .rows
            .iter()
            .find(|row| Some(row.id) == self.batch.source)
            .and_then(|row| row.path.as_deref());
        let mut miniature = self
            .finding
            .pictures
            .miniature(None, made.format)
            .titled(&made.title);
        miniature.picture = self
            .finding
            .pictures
            .ready_at(path, made.start + PICTURE_AT);
        // Waiting to try again is not work: it says so, with no bar.
        let retries = match &made.state {
            MadeState::Working(step, Some(job)) => {
                let usual = Text::BatchWorking(*step);
                Some(how_it_goes(job, usual)).filter(|says| *says != usual)
            }
            _ => None,
        };
        let (tone, says) = match &made.state {
            MadeState::Working(step, _) if retries.is_some() => {
                (Tone::Neutral, Text::BatchWaiting(*step))
            }
            MadeState::Working(step, _) => (Tone::Info, Text::BatchWorking(*step)),
            MadeState::Waiting(step) => (Tone::Neutral, Text::BatchWaiting(*step)),
            MadeState::Halted(MakingHalt::TextToRead) => (Tone::Warning, Text::BatchWaitsForYou),
            MadeState::Halted(_) => (Tone::Warning, Text::BatchHalted),
            MadeState::Made(goal) => (
                Tone::Success,
                match goal {
                    MakingGoal::Edit => Text::BatchMadeEdit,
                    MakingGoal::Render => Text::BatchMadeRender,
                    MakingGoal::Posts => Text::BatchMadePosts,
                },
            ),
            MadeState::NotCut => (Tone::Neutral, Text::BatchNotCut),
        };
        let progress = match &made.state {
            MadeState::Working(_, Some(job)) if retries.is_none() => Some(kit::progress(
                ("result-progress", ix),
                f32::from(job.progress().percent()),
                None,
                cx,
            )),
            _ => None,
        };
        let why = match &made.state {
            MadeState::Halted(halt) => Some(
                v_flex()
                    .min_w_0()
                    .gap_1()
                    .child(kit::field_note(bardo.halt_text(video, halt), cx))
                    .children(kit::ways_to(
                        bardo.halt_way_out(halt),
                        ("halted", ix),
                        bardo,
                    )),
            ),
            _ => retries.map(|says| kit::note_said(says, bardo, cx)),
        };
        let blocked = made.blocked.iter().map(|blocked| {
            let network = bardo.text(Text::NetworkName(blocked.network));
            let reason = bardo.gate_text(&blocked.gate);
            kit::field_note(
                bardo.text_with(
                    Text::BatchBlocked,
                    &[("network", &network), ("reason", &reason)],
                ),
                cx,
            )
        });
        // To watch is said once there is nothing more to wait for.
        let under_way = !made.plays || is_under_way(made);
        let shown = (self.batch.playing.as_ref())
            .is_some_and(|playing| playing.video() == video && playing.held.player.is_playing());
        let play = kit::icon_button(
            ("play-result", ix),
            if shown {
                IconName::Pause
            } else {
                IconName::Play
            },
            if shown {
                tr(bardo, Text::ReadingPause)
            } else {
                bardo
                    .text_with(Text::BatchPlay, &[("title", &made.title)])
                    .into()
            },
            kit::Rank::Quiet,
        )
        .disabled(!made.plays)
        .with_button(|button| button.selected(shown))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            let held = (this.batch.playing.as_ref()).is_some_and(|held| held.video() == video);
            if held {
                this.toggle_results(cx);
            } else {
                this.play_results(vec![video], 0, window, cx);
            }
        }));
        let watched = (made.to_watch && !under_way).then(|| {
            kit::icon_button(
                ("watch-result", ix),
                IconName::Check,
                tr(bardo, Text::BatchWatched),
                kit::Rank::Quiet,
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_watched(&[video], cx)),
            )
        });
        let open = kit::button(
            ("open-result", ix),
            tr(bardo, Text::BatchOpen),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_video(video, cx)));
        let again = made.can_go_on.then(|| {
            // What stopped it may be over, when the user did the step.
            let says = if matches!(made.state, MadeState::Halted(_)) {
                Text::BatchAgain
            } else {
                Text::BatchContinue
            };
            kit::button(
                ("continue-result", ix),
                tr(bardo, says),
                kit::Rank::Secondary,
            )
            .disabled(ask.is_some())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.go_on_with(AskedFor::GoOn(video), BudgetConsent::Ask, cx)
            }))
        });
        let mut length = Fact::new(bardo.clock(made.length.as_secs()));
        length.figure = true;
        kit::card(cx)
            .p_3()
            .gap_2()
            .min_w_0()
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(kit::miniature(&miniature, PICTURE, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_body()
                                    .font_semibold()
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .child(SharedString::from(made.title.clone())),
                            )
                            .child(kit::facts(&[length], cx)),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(kit::chip(tone, tr(bardo, says), cx))
                    .children(
                        (made.to_watch && !under_way)
                            .then(|| kit::chip(Tone::Info, tr(bardo, Text::BatchToWatch), cx)),
                    ),
            )
            .children(progress)
            .children(why)
            .children(blocked)
            .children(self.made_posts(video, cx))
            .children(ask)
            // At the foot of its tile, in line with the one beside it.
            .child(
                h_flex()
                    .mt_auto()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .child(open)
                    .children(again)
                    // Together, whichever line they fall on.
                    .child(
                        h_flex()
                            .flex_none()
                            .ml_auto()
                            .gap_1()
                            .children(watched)
                            .child(play),
                    ),
            )
            .into_any_element()
    }

    /// The player of the videos made, in the source's player's place.
    pub(super) fn results_foot(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let playing = self.batch.playing.as_ref()?;
        let video = playing.video();
        let made = self.batch.made.iter().find(|made| made.project == video)?;
        let bardo = self.bardo.read(cx);
        let narrow = is_narrow(window);
        let large = self.transcript.large;
        let ((height, most), share) = match (large, narrow) {
            (true, _) => (LARGE_SCREEN, LARGE_SHARE),
            (false, true) => (NARROW_SCREEN, SCREEN_SHARE),
            (false, false) => (SCREEN, SCREEN_SHARE),
        };
        let room = crate::appearance::measure(window.viewport_size().height);
        let height = height.min(room * share);
        let size = playing.held.player.size();
        let width = (height * size.width as f32 / size.height.max(1) as f32).min(most);
        let screen = div()
            .flex_none()
            .w(kit::scaled(width))
            .h(kit::scaled(height))
            .bg(gpui_kit::black())
            .rounded_md()
            .overflow_hidden()
            .children(playing.frame.clone().map(|frame| {
                img(ImageSource::Render(frame))
                    .size_full()
                    .object_fit(ObjectFit::Contain)
            }));
        let runs = playing.held.player.is_playing();
        let toggle = kit::icon_button(
            "toggle-result",
            if runs {
                IconName::Pause
            } else {
                IconName::Play
            },
            tr(
                bardo,
                if runs {
                    Text::ReadingPause
                } else {
                    Text::ReadingPlay
                },
            ),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_results(cx)));
        let (at, count) = (playing.at, playing.queue.len());
        let step = |id: &'static str, icon: Lucide, text: Text, to: Option<usize>| {
            kit::icon_button(id, icon, tr(bardo, text), kit::Rank::Quiet)
                .disabled(to.is_none())
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    let queue = this.batch.playing.as_ref().map(|held| held.queue.clone());
                    if let Some((queue, to)) = queue.zip(to) {
                        this.play_results(queue, to, window, cx);
                    }
                }))
        };
        let steps = (count > 1).then(|| {
            let of = bardo.text_with(
                Text::BatchPlaying,
                &[
                    ("number", &(at + 1).to_string()),
                    ("count", &count.to_string()),
                ],
            );
            h_flex()
                .gap_1()
                .items_center()
                .child(step(
                    "previous-result",
                    Lucide::ChevronLeft,
                    Text::BatchPrevious,
                    at.checked_sub(1),
                ))
                .child(kit::field_note(of, cx).flex_none())
                .child(step(
                    "next-result",
                    Lucide::ChevronRight,
                    Text::BatchNext,
                    Some(at + 1).filter(|next| *next < count),
                ))
        });
        let range = playing.held.range;
        let position = if playing.seeking {
            Duration::from_secs_f32(playing.seek.read(cx).value().start().max(0.))
        } else {
            playing.held.player.position().saturating_sub(range.start)
        };
        let line = kit::called(
            "batch-seek",
            tr(bardo, Text::PlayPosition),
            Slider::new(&playing.seek).horizontal(),
        );
        let time = kit::field_note(
            format!(
                "{} / {}",
                bardo.clock(position.as_secs()),
                bardo.clock(range.length().as_secs())
            ),
            cx,
        )
        .flex_none();
        let size = kit::icon_button(
            "result-size",
            if large {
                IconName::Minimize
            } else {
                IconName::Maximize
            },
            tr(
                bardo,
                if large {
                    Text::ReadingSmaller
                } else {
                    Text::ReadingLarger
                },
            ),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.transcript.large = !this.transcript.large;
            cx.notify();
        }));
        let close = kit::icon_button(
            "close-results",
            IconName::Close,
            tr(bardo, Text::BatchClose),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.close_results(window, cx);
            cx.notify();
        }));
        let piece = (playing.held.played == Played::Piece)
            .then(|| kit::field_note(tr(bardo, Text::BatchPlayPiece), cx));
        let failed = playing
            .held
            .player
            .error()
            .map(|error| kit::note_said(*error, bardo, cx));
        let watch = cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_watched(&[video], cx));
        let watched = (made.to_watch && !is_under_way(made)).then(|| {
            let says = tr(bardo, Text::BatchWatched);
            if narrow {
                kit::icon_button("watched-result", IconName::Check, says, kit::Rank::Quiet)
                    .on_click(watch)
                    .into_any_element()
            } else {
                kit::button("watched-result", says, kit::Rank::Quiet)
                    .on_click(watch)
                    .into_any_element()
            }
        });
        let open = kit::button(
            "open-playing-result",
            tr(bardo, Text::BatchOpen),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_video(video, cx)));
        Some(
            h_flex()
                .w_full()
                .gap_3()
                .items_start()
                .child(screen)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_start()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_body()
                                        .font_semibold()
                                        .line_clamp(2)
                                        .text_ellipsis()
                                        .child(SharedString::from(made.title.clone())),
                                )
                                .child(size)
                                .child(close),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                .child(toggle)
                                .child(time)
                                .children(steps),
                        )
                        .child(line)
                        .children(piece)
                        .children(failed)
                        .child(h_flex().flex_wrap().gap_2().child(open).children(watched)),
                )
                .into_any_element(),
        )
    }
}
