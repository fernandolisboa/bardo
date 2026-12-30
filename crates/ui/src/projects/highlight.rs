//! The Highlight stage of a video that is a highlight (#709): the part of
//! the source it was cut from, how the cut goes, what is said in it, and
//! its voice and its soundtrack (#714), and whom it credits and where. Cutting, crediting and the rules live in
//! `bardo_app`; this file maps them to the screen.

use bardo_app::bardo_domain::{
    CaptionLanguage, CreditPlaces, Job, JobFailureKind, JobId, JobState, MakingStep, NarratedPart,
    OnScreenCredit, PartPlace, PieceVoiceId, VideoCredit, VideoFormat, VideoProjectId, VoiceOrder,
    VoiceTreatment, source_on_screen,
};
use bardo_app::{
    Bardo, BudgetConsent, CaptionsPlan, Control, FollowingState, HighlightCaptions, HighlightError,
    HighlightStage, HighlightVoice, JobActionError, MakingState, PartView, Pictured, SpendEstimate,
    Stage, Text, TourAnchor, VoicePlan, WayOut, making_failure,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, Entity, SharedString, Subscription, Window, div};

use super::{OpenSource, ProjectsScreen, muted, stage_video};
use crate::batches::BatchesMoved;
use crate::caption_languages::{CaptionFields, CaptionsAsked};
use crate::highlights::{how_it_goes, open_keys};
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::miniatures::MiniatureLoader;
use crate::narrated::{PartFields, PartMoved};
use crate::shell::tr;
use crate::sound::{
    SoundtrackChosen, SoundtrackDeleted, SoundtrackPicker, Under, VoiceAsked, VoiceFields,
    speaker_name,
};
use crate::spend::{budget_question, usual_price};
use crate::touches::touches_on;

/// What is said shows in this many lines, and all of it when asked for,
/// past this many letters.
const WORDS_LINES: usize = 6;
const WORDS_FOLD: usize = 420;
/// How tall the highlight's picture is.
const PICTURE: f32 = 64.;

/// The credit's fields and what the stage holds between two frames.
pub(super) struct CreditForm {
    author: Entity<InputState>,
    title: Entity<InputState>,
    address: Entity<InputState>,
    /// The credit the fields were last filled with, and whose it is.
    filled: Option<(VideoProjectId, VideoCredit)>,
    /// All that is said shows, however long.
    all_words: bool,
    /// The moment that stands for the highlight, and its miniature.
    picture: Option<Pictured>,
    pictures: MiniatureLoader,
    problem: Option<Text>,
    /// Going on would pass a budget: what it costs, for the user to answer.
    ask: Option<SpendEstimate>,
    sound: Sound,
    languages: Languages,
    /// What a narrator says before the highlight, and after it (#715).
    parts: [Entity<PartFields>; 2],
    /// They show: the highlight is cut.
    parts_shown: bool,
    _said: [Subscription; 2],
    _typed: [Subscription; 3],
}

/// The highlight's voice and its soundtrack, as the stage shows them.
struct Sound {
    /// The voices there are; `None` until the highlight is cut.
    view: Option<HighlightVoice>,
    fields: Entity<VoiceFields>,
    soundtrack: Entity<SoundtrackPicker>,
    /// Whose voice the fields were set to, until another is taken.
    set_to: Option<VideoProjectId>,
    /// Another was just taken: the fields say what it plays now.
    took: bool,
    /// What doing what the fields ask takes.
    plan: Option<Result<VoicePlan, Text>>,
    /// The same for the rest of a cut that grew.
    rest: Option<VoicePlan>,
    /// It would pass a budget: what it costs, and whether it is the rest.
    ask: Option<(SpendEstimate, bool)>,
    problem: Option<Text>,
    _changes: [Subscription; 3],
}

impl Sound {
    fn new(bardo: &Entity<Bardo>, window: &mut Window, cx: &mut Context<ProjectsScreen>) -> Self {
        let fields = cx.new(|cx| VoiceFields::new(bardo.clone(), window, cx));
        let soundtrack = cx.new(|cx| SoundtrackPicker::new(bardo.clone(), window, cx));
        let changes = [
            cx.subscribe(
                &fields,
                |this: &mut ProjectsScreen, _, _: &VoiceAsked, cx| {
                    let sound = &mut this.highlight_form.sound;
                    sound.ask = None;
                    sound.problem = None;
                    this.plan_voice(cx);
                    cx.notify();
                },
            ),
            cx.subscribe(
                &soundtrack,
                |this: &mut ProjectsScreen, _, SoundtrackChosen(chosen), cx| {
                    this.lay_soundtrack(*chosen, cx)
                },
            ),
            cx.subscribe(
                &soundtrack,
                |this: &mut ProjectsScreen, _, _: &SoundtrackDeleted, cx| {
                    this.reload_soon = true;
                    cx.notify();
                },
            ),
        ];
        Self {
            view: None,
            fields,
            soundtrack,
            set_to: None,
            took: false,
            plan: None,
            rest: None,
            ask: None,
            problem: None,
            _changes: changes,
        }
    }
}

/// The highlight's captions in another language (#718), as the stage shows
/// them.
struct Languages {
    /// `None` until the highlight is cut.
    view: Option<HighlightCaptions>,
    fields: Entity<CaptionFields>,
    /// What translating what is left takes.
    plan: Option<CaptionsPlan>,
    /// It would pass a budget: what it costs.
    ask: Option<SpendEstimate>,
    problem: Option<Text>,
    _asked: Subscription,
}

impl Languages {
    fn new(bardo: &Entity<Bardo>, window: &mut Window, cx: &mut Context<ProjectsScreen>) -> Self {
        let fields = cx.new(|cx| CaptionFields::new(bardo.clone(), window, cx));
        let asked = cx.subscribe(
            &fields,
            |this: &mut ProjectsScreen, _, CaptionsAsked(choice), cx| {
                this.show_captions_in(*choice, cx)
            },
        );
        Self {
            view: None,
            fields,
            plan: None,
            ask: None,
            problem: None,
            _asked: asked,
        }
    }
}

impl CreditForm {
    pub(super) fn new(
        bardo: &Entity<Bardo>,
        window: &mut Window,
        cx: &mut Context<ProjectsScreen>,
    ) -> Self {
        let [author, title, address] =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let typed = [&author, &title, &address].map(|input| {
            cx.subscribe(input, |this: &mut ProjectsScreen, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.keep_credit(cx);
                }
            })
        });
        let parts = PartPlace::ALL
            .map(|place| cx.new(|cx| PartFields::new(bardo.clone(), place, window, cx)));
        let said = [&parts[0], &parts[1]].map(|part| {
            cx.subscribe(part, |this: &mut ProjectsScreen, _, _: &PartMoved, cx| {
                this.reload_soon = true;
                cx.emit(BatchesMoved);
                cx.notify();
            })
        });
        Self {
            author,
            title,
            address,
            filled: None,
            all_words: false,
            picture: None,
            pictures: MiniatureLoader::default(),
            problem: None,
            ask: None,
            sound: Sound::new(bardo, window, cx),
            languages: Languages::new(bardo, window, cx),
            parts,
            parts_shown: false,
            _said: said,
            _typed: typed,
        }
    }

    fn typed(&self, cx: &App) -> VideoCredit {
        VideoCredit::typed(
            &self.author.read(cx).value(),
            &self.title.read(cx).value(),
            &self.address.read(cx).value(),
        )
    }
}

impl ProjectsScreen {
    pub(super) fn load_highlight(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        let read = bardo.highlight_stage(id);
        self.highlight = match read {
            Ok(stage) => stage,
            Err(error) => {
                tracing::warn!("a highlight's video was not read: {error}");
                self.error = Some(Text::HighlightsNotLoaded);
                None
            }
        };
        self.want_highlight_picture(id, cx);
        self.load_sound(id, cx);
        self.load_languages(id, cx);
        self.load_parts(id, window, cx);
        // Refilled only when the stored credit changes, so typing stays.
        if let Some(stage) = &self.highlight {
            let stored = (id, stage.video.credit.clone());
            if self.highlight_form.filled.as_ref() != Some(&stored) {
                let form = &self.highlight_form;
                for (input, text) in [
                    (&form.author, &stored.1.author),
                    (&form.title, &stored.1.title),
                    (&form.address, &stored.1.address),
                ] {
                    input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
                }
                self.highlight_form.filled = Some(stored);
            }
        }
    }

    /// The picture of the highlight, once its piece is there.
    fn want_highlight_picture(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        let picture = (self.highlight.is_some())
            .then(|| self.bardo.read(cx).video_picture(id))
            .flatten();
        self.highlight_form.picture.clone_from(&picture);
        let bardo = self.bardo.clone();
        self.highlight_form.pictures.want(
            picture,
            &bardo,
            |this: &mut Self| &mut this.highlight_form.pictures,
            cx,
        );
    }

    /// Another video opens: what was typed is kept, and nothing said of
    /// this one stays.
    pub(super) fn leave_highlight(&mut self, cx: &mut Context<Self>) {
        self.keep_credit(cx);
        let form = &mut self.highlight_form;
        form.filled = None;
        form.all_words = false;
        form.problem = None;
        form.ask = None;
        form.sound.view = None;
        form.languages.view = None;
        form.languages.ask = None;
        form.languages.problem = None;
        form.parts_shown = false;
        for part in &form.parts {
            part.update(cx, |part, cx| part.close(cx));
        }
        form.sound.set_to = None;
        form.sound.took = false;
        form.sound.ask = None;
        form.sound.problem = None;
        form.sound
            .soundtrack
            .update(cx, |picker, cx| picker.start(cx));
        self.highlight = None;
    }

    pub(super) fn highlight_stopping(&self) -> bool {
        self.highlight
            .as_ref()
            .is_some_and(|stage| stage.making == MakingState::Stopping)
    }

    /// Saves the credit as typed, when the video has one of its own.
    fn keep_credit(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.highlight.as_ref().map(|stage| &stage.video) else {
            return;
        };
        let typed = self.highlight_form.typed(cx);
        if !video.own_credit || typed == video.credit {
            return;
        }
        let places = video.places;
        self.set_credit(Some(typed), places, cx);
    }

    fn set_credit(
        &mut self,
        own: Option<VideoCredit>,
        places: CreditPlaces,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.highlight.as_ref().map(|stage| stage.video.project) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let saved = bardo.set_highlight_credit(id, own, places);
        let now = bardo.highlight_stage(id).ok().flatten();
        self.highlight_form.problem = saved.err().map(|error| {
            tracing::warn!("a highlight's credit was not saved: {error}");
            error.message()
        });
        if now.is_some() {
            self.highlight = now;
        }
        // The posts and the files that carried the old one say so.
        self.reload_soon = true;
        cx.notify();
    }

    /// Changes where the credit shows, with what is typed kept.
    fn set_places(&mut self, change: impl FnOnce(&mut CreditPlaces), cx: &mut Context<Self>) {
        let Some(video) = self.highlight.as_ref().map(|stage| &stage.video) else {
            return;
        };
        let own = video.own_credit.then(|| self.highlight_form.typed(cx));
        let mut places = video.places;
        change(&mut places);
        self.set_credit(own, places, cx);
    }

    fn follow_source(&mut self, follows: bool, cx: &mut Context<Self>) {
        let Some(video) = self.highlight.as_ref().map(|stage| &stage.video) else {
            return;
        };
        let own = (!follows).then(|| video.credit.clone());
        self.set_credit(own, video.places, cx);
    }

    fn cut_again(&mut self, consent: BudgetConsent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let form = &mut self.highlight_form;
        form.problem = None;
        form.ask = None;
        let bardo = self.bardo.read(cx);
        let halted = (self.highlight.as_ref()).is_some_and(|stage| stage.halted.is_some());
        if halted {
            // One of a batch goes on to where it was to go.
            match bardo.continue_batch(id, consent) {
                Ok(()) => cx.emit(BatchesMoved),
                Err(HighlightError::OverBudget(estimate)) => form.ask = Some(estimate),
                Err(error) => {
                    tracing::info!("a batch's video did not go on: {error}");
                    form.problem = Some(error.message());
                }
            }
            self.load(window, cx);
            cx.notify();
            return;
        }
        match bardo.continue_making(id, consent) {
            Ok(()) => {}
            Err(JobActionError::OverBudget(estimate)) => form.ask = Some(*estimate),
            Err(error) => {
                tracing::info!("a highlight was not cut again: {error}");
                form.problem = Some(error.message());
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    fn stop_job(&mut self, id: JobId, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = self.bardo.read(cx).cancel_job(id) {
            tracing::info!("a highlight's job was not stopped: {error}");
        }
        self.load(window, cx);
        cx.notify();
    }

    /// A batch took one of its videos on, or stopped it: the stage says so.
    pub fn batches_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.highlight.is_some() {
            self.load(window, cx);
        }
    }

    /// Why the batch stopped at this one, and the way on.
    fn halted(
        &self,
        says: &str,
        way: Option<WayOut>,
        first: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let asked = self.highlight_form.ask.is_some();
        let rank: kit::Asked = if first {
            kit::lead_if(!asked, kit::Lead::NextStep)
        } else {
            kit::Rank::Secondary.into()
        };
        v_flex()
            .gap_2()
            .child(kit::said_to(
                Tone::Warning,
                way,
                SharedString::from(says.to_owned()),
                bardo,
                cx,
            ))
            .child(
                h_flex().child(
                    kit::button("continue-batch", tr(bardo, Text::BatchAgain), rank)
                        .disabled(asked)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.cut_again(BudgetConsent::Ask, window, cx)
                        })),
                ),
            )
            .into_any_element()
    }

    /// The Highlight stage. `video` is its player where that has no pane of
    /// its own: what is said of the cut stands beside it.
    pub(super) fn highlight_page(
        &self,
        video: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(stage) = &self.highlight else {
            return Vec::new();
        };
        let scroll = Some(&self.page_scroll);
        let lit = |anchor: TourAnchor, element: AnyElement| {
            kit::anchor_in(anchor, element, scroll).into_any_element()
        };
        let problem = self
            .highlight_form
            .problem
            .map(|text| kit::said(Tone::Danger, text, self.bardo.read(cx), cx).into_any_element());
        let ask = self.highlight_form.ask.as_ref().map(|estimate| {
            budget_question(
                "highlight-budget",
                self.bardo.read(cx),
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.cut_again(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.highlight_form.ask = None;
                    cx.notify();
                }),
            )
        });
        let bardo = self.bardo.read(cx);
        let title = v_flex()
            .gap_1()
            .child(kit::section_heading(tr(
                bardo,
                Text::StageName(Stage::Highlight),
            )))
            .child(muted(
                cx,
                tr(
                    bardo,
                    if stage.making == MakingState::Ready {
                        Text::HighlightVideoHint
                    } else {
                        Text::HighlightVideoHintUncut
                    },
                ),
            ))
            .into_any_element();
        let cut = lit(
            TourAnchor::Control(Control::HighlightCut),
            self.cut_card(stage, cx),
        );
        let first = [title].into_iter().chain(problem).chain(ask).chain([cut]);
        let first: Vec<AnyElement> = match video {
            Some(_) => vec![stage_video::beside(video, stage_video::FACTS, first)],
            None => first.collect(),
        };
        first
            .into_iter()
            .chain(
                self.parts_card(cx)
                    .map(|card| lit(TourAnchor::Control(Control::HighlightParts), card)),
            )
            .chain(
                self.sound_card(cx)
                    .map(|card| lit(TourAnchor::Control(Control::HighlightSound), card)),
            )
            .chain(
                self.languages_card(cx)
                    .map(|card| lit(TourAnchor::Control(Control::HighlightLanguages), card)),
            )
            .chain([
                lit(
                    TourAnchor::Control(Control::HighlightCredit),
                    self.credit_card(stage, cx),
                ),
                lit(
                    TourAnchor::Control(Control::HighlightPlaces),
                    self.places_card(stage, cx),
                ),
            ])
            .collect()
    }

    /// The page's foot where the player has no pane of its own and pushes
    /// the rest down: the way on, once the highlight is cut (#1020).
    pub(super) fn highlight_foot(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let stage = self.highlight.as_ref()?;
        if stage.making != MakingState::Ready || !layout::inspector_lies_over(cx) {
            return None;
        }
        let bar = kit::save_bar(Vec::new(), self.ways_on(stage, cx), None, None);
        Some(bar.into_any_element())
    }

    /// What to do with a highlight that is cut.
    fn ways_on(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> Div {
        let bardo = self.bardo.read(cx);
        h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                kit::button(
                    "edit-highlight-video",
                    tr(bardo, Text::HighlightVideoEdit),
                    // What its narrator says comes first.
                    kit::lead_if(!stage.waits_for_text, kit::Lead::NextStep),
                )
                .debug_selector(|| "edit-highlight-video".into())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_edit(cx))),
            )
            // The cut is ready to render as it is.
            .child(
                kit::button(
                    "render-highlight-video",
                    tr(bardo, Text::HighlightVideoRender),
                    kit::Rank::Quiet,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.pick_stage(Stage::Render, cx)),
                ),
            )
    }

    /// Where it was cut from, how the cut goes and what is said in it.
    fn cut_card(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> AnyElement {
        let making = self.making(stage, cx);
        let following = self.following(stage, cx);
        let bardo = self.bardo.read(cx);
        let touches = (stage.making == MakingState::Ready).then(|| {
            let on = touches_on(bardo, &stage.touches);
            let says = if on.is_empty() {
                tr(bardo, Text::TouchesNone)
            } else {
                bardo.text_with(Text::TouchesOn, &[("options", &on)]).into()
            };
            kit::field_note(says, cx)
        });
        let video = &stage.video;
        let credit = &video.credit;
        let name = if credit.title.is_empty() {
            &video.source_file
        } else {
            &credit.title
        };
        let at = |moment: std::time::Duration| bardo.clock(moment.as_secs());
        let stretch = bardo.text_with(
            Text::HighlightVideoStretch,
            &[
                ("from", &at(video.stretch.start)),
                ("to", &at(video.stretch.end)),
            ],
        );
        let named = v_flex()
            .flex_1()
            .min_w(kit::scaled(180.))
            .gap_1()
            .child(caption(tr(bardo, Text::HighlightVideoFrom), cx))
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(SharedString::from(name.clone())),
            )
            .child(kit::field_note(stretch, cx));
        // With its file away, the way on goes through the source.
        let find_file = leads_to_source(stage);
        let source = match stage.source {
            Some(id) => h_flex().child(
                kit::button(
                    "open-highlight-source",
                    tr(bardo, Text::HighlightVideoOpenSource),
                    kit::lead_if(find_file, kit::Lead::NextStep),
                )
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(OpenSource(id)))),
            ),
            None => h_flex(),
        };
        let gone = (!stage.source_there && stage.making == MakingState::Ready)
            .then(|| kit::field_note(tr(bardo, Text::HighlightVideoSourceGone), cx));
        let picture = self
            .highlight_form
            .pictures
            .miniature(self.highlight_form.picture.as_ref(), VideoFormat::Short)
            .titled(&stage.title);
        let long = stage.words.chars().count() > WORDS_FOLD;
        let folded = long && !self.highlight_form.all_words;
        let words = if stage.words.is_empty() {
            (stage.making == MakingState::Ready).then(|| {
                let why = if stage.silent {
                    Text::HighlightVideoSilent
                } else {
                    Text::HighlightVideoNoWords
                };
                kit::said(Tone::Neutral, why, bardo, cx).into_any_element()
            })
        } else {
            let unfold = long.then(|| {
                let says = if folded {
                    Text::HighlightWordsAll
                } else {
                    Text::HighlightWordsLess
                };
                h_flex().child(
                    kit::link("highlight-video-words", tr(bardo, says)).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.highlight_form.all_words = !this.highlight_form.all_words;
                            cx.notify();
                        },
                    )),
                )
            });
            Some(
                v_flex()
                    .gap_1()
                    .child(caption(tr(bardo, Text::HighlightWords), cx))
                    .child(
                        div()
                            .text_body()
                            .when(folded, |words| {
                                words.line_clamp(WORDS_LINES).text_ellipsis()
                            })
                            .child(SharedString::from(stage.words.clone())),
                    )
                    .children(unfold)
                    .into_any_element(),
            )
        };
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .items_start()
                    .child(kit::miniature(&picture, PICTURE, cx))
                    .child(named)
                    .child(source),
            )
            .children(gone)
            .children(words)
            .children(following)
            .children(touches)
            .children(making)
            .into_any_element()
    }

    /// Whether the vertical frame follows who speaks (#710), once the
    /// highlight is cut, and looking for it again.
    fn following(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> Option<AnyElement> {
        if stage.making != MakingState::Ready {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let failure = match stage.following.as_ref()? {
            FollowingState::Working(job) => {
                let says = tr(
                    self.bardo.read(cx),
                    how_it_goes(job, Text::HighlightFollowing),
                );
                return Some(self.at_work("highlight-cut", job, says, cx));
            }
            FollowingState::Followed { anyone, .. } => {
                let says = match anyone {
                    true => Text::HighlightFollowed,
                    false => Text::HighlightFollowedNobody,
                };
                return Some(kit::note_said(says, bardo, cx).into_any_element());
            }
            // With no sound nobody is heard, and there is nobody to follow.
            FollowingState::NotLooked(_) if stage.silent => return None,
            FollowingState::NotLooked(failure) => failure.as_ref(),
        };
        let says = match failure.map(|failure| failure.kind) {
            None => Text::HighlightNotFollowed,
            Some(JobFailureKind::VisionModels) => Text::HighlightNotFollowedModels,
            Some(_) => Text::HighlightNotFollowedFile,
        };
        let details = failure.map(|failure| {
            kit::details(
                "highlight-following-failure",
                tr(bardo, Text::Details),
                vec![SharedString::from(failure.detail.clone())],
            )
        });
        Some(
            v_flex()
                .gap_2()
                .child(kit::said(Tone::Neutral, says, bardo, cx))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            kit::button(
                                "look-for-speakers",
                                tr(bardo, Text::HighlightFollow),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.look_for_speakers(window, cx)
                                },
                            )),
                        )
                        .children(details),
                )
                .into_any_element(),
        )
    }

    fn look_for_speakers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.highlight_form.problem = None;
        if let Err(error) = self.bardo.read(cx).look_for_speakers(id) {
            tracing::info!("who speaks was not looked for: {error}");
            self.highlight_form.problem = Some(error.message());
        }
        self.load(window, cx);
        cx.notify();
    }

    /// A job of the highlight at work: what it does, how far it is and
    /// stopping it.
    fn at_work(
        &self,
        name: &'static str,
        job: &Job,
        says: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let percent = job.progress().percent();
        let id = job.id();
        v_flex()
            .gap_1()
            .child(div().text_body().child(says))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(kit::progress(
                        SharedString::from(format!("{name}-progress")),
                        f32::from(percent),
                        None,
                        cx,
                    )))
                    .child(kit::field_note(format!("{percent}%"), cx).flex_none())
                    .child(
                        kit::button(
                            SharedString::from(format!("stop-{name}")),
                            tr(bardo, Text::ReadingStop),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| this.stop_job(id, window, cx),
                        )),
                    ),
            )
            .into_any_element()
    }

    /// How the cut goes, or the way on once it is there.
    fn making(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ready = stage.making == MakingState::Ready;
        if let Some(says) = &stage.halted {
            let lost = !stage.source_there && !ready;
            let halted = (!lost).then(|| {
                if stage.waits_for_text {
                    let says = tr(self.bardo.read(cx), Text::PartWaitsBelow);
                    return kit::notice(Tone::Warning, says, cx).into_any_element();
                }
                self.halted(says, stage.halted_way, !ready, cx)
            });
            let ways = (lost || ready).then(|| self.cut_stands(stage, cx));
            let both = v_flex().gap_3().children(halted).children(ways.flatten());
            return Some(both.into_any_element());
        }
        self.cut_stands(stage, cx)
    }

    /// `None` once it is cut, where the page's foot has the way on.
    fn cut_stands(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let stands = match &stage.making {
            MakingState::Waiting => h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_body()
                        .child(tr(bardo, Text::BatchWaiting(MakingStep::Cut))),
                )
                .into_any_element(),
            MakingState::Ready if layout::inspector_lies_over(cx) => return None,
            MakingState::Ready => self.ways_on(stage, cx).into_any_element(),
            MakingState::Stopping => h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_body()
                        .child(tr(bardo, Text::HighlightVideoStopping)),
                )
                .into_any_element(),
            MakingState::Working(job) => {
                // The last step: the piece is there.
                let usual = match stage.following {
                    Some(_) => Text::HighlightFollowing,
                    None => Text::HighlightVideoCutting,
                };
                self.at_work("highlight-cut", job, tr(bardo, how_it_goes(job, usual)), cx)
            }
            // Nothing can be cut any more, so there is no button to try.
            MakingState::Unfinished(_) if !stage.source_there => {
                kit::notice(Tone::Danger, tr(bardo, Text::HighlightVideoLost), cx)
                    .into_any_element()
            }
            MakingState::Unfinished(job) => {
                let failure = job
                    .as_ref()
                    .filter(|job| job.state() == JobState::Failed)
                    .and_then(|job| job.failure());
                let said = match (job, failure) {
                    (_, Some(failure)) => format!(
                        "{} {}",
                        bardo.text(Text::HighlightVideoFailed),
                        bardo.text(making_failure(failure))
                    ),
                    (Some(_), None) => bardo.text(Text::HighlightVideoStopped).into_owned(),
                    (None, None) => bardo.text(Text::HighlightVideoElsewhere).into_owned(),
                };
                let tone = if failure.is_some() {
                    Tone::Danger
                } else {
                    Tone::Neutral
                };
                let details = failure.map(|failure| {
                    kit::details(
                        "highlight-cut-failure",
                        tr(bardo, Text::Details),
                        vec![SharedString::from(failure.detail.clone())],
                    )
                });
                let keys = failure
                    .filter(|failure| failure.kind == JobFailureKind::MissingKey)
                    .map(|_| open_keys("open-keys-to-cut", bardo));
                let asked = self.highlight_form.ask.is_some();
                v_flex()
                    .gap_2()
                    .child(kit::notice(tone, SharedString::from(said), cx))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .items_center()
                            .child(
                                kit::button(
                                    "cut-highlight-again",
                                    tr(bardo, Text::HighlightVideoAgain),
                                    kit::lead_if(
                                        !asked && !leads_to_source(stage),
                                        kit::Lead::NextStep,
                                    ),
                                )
                                .disabled(asked)
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.cut_again(BudgetConsent::Ask, window, cx)
                                    },
                                )),
                            )
                            .children(keys)
                            .children(details),
                    )
                    .into_any_element()
            }
        };
        Some(stands)
    }

    // What a narrator says around it.

    fn load_parts(&mut self, id: VideoProjectId, window: &mut Window, cx: &mut Context<Self>) {
        let view = match &self.highlight {
            Some(_) => (self.bardo.read(cx).highlight_parts(id)).unwrap_or_else(|error| {
                tracing::warn!("what a narrator says was not read: {error}");
                None
            }),
            None => None,
        };
        let waits = (self.highlight.as_ref()).is_some_and(|stage| stage.waits_for_text);
        // The first text that waits leads.
        let leads = view.as_ref().filter(|_| waits).and_then(|view| {
            let waiting = |part: &&PartView| part.part.as_ref().is_some_and(NarratedPart::waits);
            Some(view.parts.iter().find(waiting)?.place)
        });
        self.highlight_form.parts_shown = view.is_some();
        for (place, part) in PartPlace::ALL.into_iter().zip(&self.highlight_form.parts) {
            part.update(cx, |part, cx| match &view {
                Some(view) => part.show(id, view, leads == Some(place), window, cx),
                None => part.close(cx),
            });
        }
    }

    fn parts_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = &self.highlight_form;
        if !form.parts_shown {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let [opening, closing] = form.parts.clone();
        Some(
            kit::card(cx)
                .p_4()
                .gap_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(kit::section_heading(tr(bardo, Text::PartTitle)))
                        .child(kit::field_note(tr(bardo, Text::PartHint), cx)),
                )
                .child(opening)
                .child(closing)
                .into_any_element(),
        )
    }

    // The voice and the soundtrack.

    fn load_sound(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let view = match &self.highlight {
            Some(_) => bardo.highlight_voice(id).unwrap_or_else(|error| {
                tracing::warn!("a highlight's voices were not read: {error}");
                None
            }),
            None => None,
        };
        let narrators = view.as_ref().map(|view| {
            bardo.voice_narrators(view.project).unwrap_or_else(|error| {
                tracing::warn!("the narrators were not read: {error}");
                Vec::new()
            })
        });
        let length = bardo.highlight_soundtrack_length(id).unwrap_or_default();
        let published = (self.highlight.as_ref())
            .map(|stage| stage.channel_language.to_offer(&stage.words))
            .unwrap_or_default();
        let sound = &mut self.highlight_form.sound;
        if let (Some(view), Some(narrators)) = (&view, narrators) {
            let choice = match sound.set_to {
                Some(set_to) if set_to == id => sound.fields.read(cx).choice(),
                // What did not work out is there to try again, unless
                // another voice was taken since.
                _ if !sound.took => view.again.unwrap_or(view.choice),
                _ => view.choice,
            };
            sound.set_to = Some(id);
            sound.took = false;
            let narrators = (narrators.iter())
                .map(|persona| (persona.id, persona.details.name().to_owned()))
                .collect();
            let people = view.people.clone();
            sound.fields.update(cx, |fields, cx| {
                fields.publish_in(published);
                fields.show(choice, narrators, people, cx)
            });
            let video = self.highlight.as_ref().map(|stage| &stage.video);
            let under = match video.map(|video| (video.soundtrack, &video.soundtrack_file)) {
                Some((Some(id), _)) => Under::Track(id),
                Some((None, Some(_))) => Under::Removed,
                _ => Under::Nothing,
            };
            let project = view.project;
            sound
                .soundtrack
                .update(cx, |picker, cx| picker.show(under, project, length, cx));
        }
        self.highlight_form.sound.view = view;
        self.plan_voice(cx);
    }

    fn plan_voice(&mut self, cx: &App) {
        let bardo = self.bardo.read(cx);
        let sound = &mut self.highlight_form.sound;
        let (Some(id), Some(view)) = (sound.set_to, &sound.view) else {
            return;
        };
        let choice = sound.fields.read(cx).choice();
        sound.plan = Some(
            bardo
                .voice_plan(id, &choice)
                .map_err(|error| error.message()),
        );
        sound.rest = (!view.missing.is_zero())
            .then(|| bardo.rest_of_voice_plan(id).ok())
            .flatten();
    }

    /// Does what the fields ask, or the rest of the voice in use.
    fn treat_voice(
        &mut self,
        rest: bool,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let sound = &mut self.highlight_form.sound;
        sound.ask = None;
        sound.problem = None;
        let choice = sound.fields.read(cx).choice();
        let bardo = self.bardo.read(cx);
        let done = if rest {
            bardo.finish_voice(id, consent)
        } else {
            bardo.treat_voice(id, &choice, consent)
        };
        match done {
            Ok(()) => {}
            Err(HighlightError::OverBudget(estimate)) => sound.ask = Some((estimate, rest)),
            Err(error) => {
                tracing::info!("a highlight's voice was not made: {error}");
                sound.problem = Some(error.message());
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    fn use_voice(
        &mut self,
        voice: Option<PieceVoiceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let used = self.bardo.read(cx).use_voice(id, voice);
        let sound = &mut self.highlight_form.sound;
        sound.ask = None;
        sound.problem = used.err().map(|error| {
            tracing::warn!("a highlight took no other voice: {error}");
            error.message()
        });
        // The fields say what it plays now.
        sound.set_to = None;
        sound.took = true;
        self.load(window, cx);
        cx.notify();
    }

    fn lay_soundtrack(
        &mut self,
        chosen: Option<bardo_app::bardo_domain::SoundtrackId>,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        if let Err(error) = self.bardo.read(cx).set_highlight_soundtrack(id, chosen) {
            tracing::warn!("a highlight took no other soundtrack: {error}");
            let problem = error.message();
            (self.highlight_form.sound.soundtrack).update(cx, |picker, cx| picker.say(problem, cx));
        }
        self.reload_soon = true;
        cx.notify();
    }

    /// The voice and the soundtrack of a highlight that is cut.
    fn sound_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sound = &self.highlight_form.sound;
        let view = sound.view.as_ref()?;
        let voices = (view.voices.len() > 1).then(|| self.voices(view, cx));
        let job = view.job.as_ref().map(|job| self.voice_job(view, job, cx));
        let apply = self.apply_voice(view, cx);
        let bardo = self.bardo.read(cx);
        Some(
            kit::card(cx)
                .p_4()
                .gap_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(kit::section_heading(tr(bardo, Text::SoundTitle)))
                        .child(kit::field_note(tr(bardo, Text::SoundHint), cx)),
                )
                .child(
                    v_flex()
                        .gap_3()
                        .child(sound.fields.clone())
                        .children(
                            sound
                                .problem
                                .map(|problem| kit::said(Tone::Danger, problem, bardo, cx)),
                        )
                        .children(job)
                        .children(apply)
                        .children(voices),
                )
                .child(sound.soundtrack.clone())
                .into_any_element(),
        )
    }

    /// What doing what the fields ask sends and costs, and its button.
    fn apply_voice(&self, view: &HighlightVoice, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sound = &self.highlight_form.sound;
        if view.job.as_ref().is_some_and(|job| job.state().is_active()) {
            return None;
        }
        let bardo = self.bardo.read(cx);
        if let Some((estimate, false)) = &sound.ask {
            return Some(self.voice_budget(estimate, false, cx));
        }
        let plan = match sound.plan.as_ref()? {
            Ok(plan) => plan,
            Err(problem) => {
                return Some(kit::note_said(*problem, bardo, cx).into_any_element());
            }
        };
        if plan.in_use {
            return None;
        }
        let made = plan.sound.is_zero();
        let treatment = sound.fields.read(cx).choice().treatment;
        let says = match treatment {
            _ if made => Text::SoundApplyMade,
            VoiceTreatment::Change => Text::SoundApplyChange,
            VoiceTreatment::Dub => Text::SoundApplyDub,
            _ => Text::SoundApplyClean,
        };
        let note = if made {
            (treatment != VoiceTreatment::AsFilmed)
                .then(|| kit::field_note(tr(bardo, Text::SoundMadeBefore), cx).into_any_element())
        } else {
            Some(self.sends(plan, treatment == VoiceTreatment::Dub, cx))
        };
        let no_key =
            (plan.missing_key).then(|| kit::said(Tone::Warning, Text::SoundNoKey, bardo, cx));
        let button = kit::paid(
            "treat-voice",
            tr(bardo, says),
            kit::Rank::Secondary,
            (!made)
                .then(|| usual_price(bardo, &plan.estimate))
                .flatten(),
        )
        .disabled(plan.missing_key)
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.treat_voice(false, BudgetConsent::Ask, window, cx)
        }));
        Some(
            v_flex()
                .gap_2()
                .children(note)
                .children(no_key)
                .child(h_flex().flex_wrap().gap_2().child(button))
                .into_any_element(),
        )
    }

    /// Whether a voice that passes a budget is made anyway; `rest` is of the
    /// one in use.
    fn voice_budget(
        &self,
        estimate: &SpendEstimate,
        rest: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        budget_question(
            "voice-budget",
            self.bardo.read(cx),
            estimate,
            cx,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.treat_voice(rest, BudgetConsent::Confirmed, window, cx)
            }),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.highlight_form.sound.ask = None;
                cx.notify();
            }),
        )
    }

    /// How much sound goes out, to whom and for how much.
    fn sends(&self, plan: &VoicePlan, dub: bool, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let length = bardo.clock(plan.sound.as_millis().div_ceil(1000) as u64);
        let provider = bardo.text(Text::ProviderName(
            bardo_app::bardo_domain::Provider::ElevenLabs,
        ));
        if dub && !plan.estimate.is_partial() {
            // Its price stands out from what the other voices cost, but not
            // beside a key that has to be saved first.
            let cost = bardo.money(plan.estimate.total());
            let says = bardo.text_with(
                Text::SoundDubSends,
                &[
                    ("length", &length),
                    ("provider", &provider),
                    ("cost", &cost),
                ],
            );
            return if plan.missing_key {
                kit::field_note(says, cx).into_any_element()
            } else {
                kit::notice(Tone::Warning, says, cx).into_any_element()
            };
        }
        kit::field_note(
            bardo.text_with(
                Text::SoundSends,
                &[("length", &length), ("provider", &provider)],
            ),
            cx,
        )
        .into_any_element()
    }

    /// The part of a cut that grew which still plays as filmed, under the
    /// voice in use: it is about that one, whatever the fields ask.
    fn voice_missing(&self, view: &HighlightVoice, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sound = &self.highlight_form.sound;
        let plan = sound.rest.as_ref()?;
        let bardo = self.bardo.read(cx);
        let working = view.job.as_ref().is_some_and(|job| job.state().is_active());
        let says = kit::notice(Tone::Warning, tr(bardo, Text::SoundMissing), cx);
        let dub = (view.in_use())
            .and_then(|voice| voice.order.as_ref())
            .is_some_and(|order| order.dub.is_some());
        let way = match &sound.ask {
            _ if working => None,
            Some((estimate, true)) => Some(self.voice_budget(estimate, true, cx)),
            ask => {
                let button = kit::paid(
                    "finish-voice",
                    tr(bardo, Text::SoundRest),
                    kit::Rank::Secondary,
                    usual_price(bardo, &plan.estimate),
                )
                .disabled(plan.missing_key || ask.is_some())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.treat_voice(true, BudgetConsent::Ask, window, cx)
                }));
                // What the fields ask says it already.
                let said =
                    matches!(&sound.plan, Some(Ok(asked)) if asked.missing_key && !asked.in_use);
                let no_key = (plan.missing_key && !said)
                    .then(|| kit::said(Tone::Warning, Text::SoundNoKey, bardo, cx));
                Some(
                    v_flex()
                        .gap_2()
                        .child(self.sends(plan, dub, cx))
                        .children(no_key)
                        .child(h_flex().flex_wrap().gap_2().child(button))
                        .into_any_element(),
                )
            }
        };
        Some(
            v_flex()
                .gap_2()
                .child(says)
                .children(way)
                .into_any_element(),
        )
    }

    /// The voice being made, or why the last one was not.
    fn voice_job(&self, view: &HighlightVoice, job: &Job, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let voice = order_name(bardo, view, view.asked.as_ref());
        let named = |text: Text| bardo.text_with(text, &[("voice", &voice)]);
        if job.state().is_active() {
            let making = SharedString::from(named(Text::SoundWorking));
            return match how_it_goes(job, Text::SoundWorking) {
                Text::SoundWorking => self.at_work("voice", job, making, cx),
                waits => {
                    let waits = tr(bardo, waits);
                    v_flex()
                        .gap_1()
                        .child(div().text_body().child(making))
                        .child(self.at_work("voice", job, waits, cx))
                        .into_any_element()
                }
            };
        }
        let failure = (job.state() == JobState::Failed)
            .then(|| job.failure())
            .flatten();
        let (tone, says) = match (job.state(), failure) {
            (JobState::Failed, Some(failure)) => (
                Tone::Danger,
                format!(
                    "{} {}",
                    named(Text::SoundFailed),
                    bardo.text(making_failure(failure))
                ),
            ),
            (JobState::Failed, None) => (Tone::Danger, named(Text::SoundFailed)),
            _ => (Tone::Neutral, named(Text::SoundStopped)),
        };
        let ways = failure.map(|failure| {
            let keys = (failure.kind == JobFailureKind::MissingKey)
                .then(|| open_keys("open-keys-to-voice-again", bardo));
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .children(keys)
                .child(kit::details(
                    "voice-failure",
                    tr(bardo, Text::Details),
                    vec![SharedString::from(failure.detail.clone())],
                ))
        });
        v_flex()
            .gap_1()
            .child(kit::notice(tone, says, cx))
            .children(ways)
            .into_any_element()
    }

    /// The voices there are, each to be used for free.
    fn voices(&self, view: &HighlightVoice, cx: &mut Context<Self>) -> AnyElement {
        let mut missing = self.voice_missing(view, cx);
        let bardo = self.bardo.read(cx);
        let working = view.job.as_ref().is_some_and(|job| job.state().is_active());
        let rows = view.voices.iter().enumerate().map(|(index, voice)| {
            let id = voice.id;
            let end = if voice.in_use {
                kit::chip(Tone::Success, tr(bardo, Text::SoundInUse), cx).into_any_element()
            } else {
                kit::button(
                    ("use-voice", index),
                    tr(bardo, Text::SoundUse),
                    kit::Rank::Secondary,
                )
                .disabled(working)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.use_voice(id, window, cx)
                }))
                .into_any_element()
            };
            let row = h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_body()
                        .child(SharedString::from(order_name(
                            bardo,
                            view,
                            voice.order.as_ref(),
                        ))),
                )
                .child(end);
            let missing = voice.in_use.then(|| missing.take()).flatten();
            let uncovered = (voice.in_use && !view.uncovered.is_empty())
                .then(|| kit::notice(Tone::Warning, tr(bardo, Text::SoundUncovered), cx));
            v_flex()
                .gap_2()
                .child(row)
                .children(missing)
                .children(uncovered)
        });
        v_flex()
            .gap_2()
            .child(caption(tr(bardo, Text::SoundVersions), cx))
            .children(rows)
            .into_any_element()
    }

    // The captions in another language.

    fn load_languages(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let view = match &self.highlight {
            Some(_) => bardo.highlight_captions(id).unwrap_or_else(|error| {
                tracing::warn!("a highlight's captions were not read: {error}");
                None
            }),
            None => None,
        };
        let plan = (view.as_ref())
            .filter(|view| view.waiting > 0)
            .and_then(|view| bardo.captions_plan(id, view.choice).ok());
        let languages = &mut self.highlight_form.languages;
        if let Some(view) = &view {
            let choice = view.choice;
            languages
                .fields
                .update(cx, |fields, cx| fields.show(choice, cx));
        }
        languages.view = view;
        languages.plan = plan;
    }

    /// Shows the captions as chosen; what is not translated yet waits for
    /// the button.
    fn show_captions_in(&mut self, choice: CaptionLanguage, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let set = self.bardo.read(cx).set_caption_language(id, choice);
        let languages = &mut self.highlight_form.languages;
        languages.ask = None;
        languages.problem = set.err().map(|error| {
            tracing::warn!("a highlight's captions took no other language: {error}");
            error.message()
        });
        self.load_languages(id, cx);
        // The credit and the posts follow it.
        self.reload_soon = true;
        cx.notify();
    }

    fn translate_captions(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let asked = self.bardo.read(cx).translate_captions(id, consent);
        let languages = &mut self.highlight_form.languages;
        languages.ask = None;
        languages.problem = None;
        match asked {
            Ok(()) => {}
            Err(HighlightError::OverBudget(estimate)) => languages.ask = Some(estimate),
            Err(error) => {
                tracing::info!("a highlight's captions were not translated: {error}");
                languages.problem = Some(error.message());
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    /// The captions' other language, of a highlight that is cut.
    fn languages_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let languages = &self.highlight_form.languages;
        let view = languages.view.as_ref()?;
        let standing = self.captions_standing(view, cx);
        let bardo = self.bardo.read(cx);
        let nobody = !view.said;
        Some(
            kit::card(cx)
                .p_4()
                .gap_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(kit::section_heading(tr(bardo, Text::CaptionsTitle)))
                        .child(kit::field_note(tr(bardo, Text::CaptionsHint), cx)),
                )
                .children((!nobody).then(|| languages.fields.clone()))
                .children(
                    languages
                        .problem
                        .map(|problem| kit::said(Tone::Danger, problem, bardo, cx)),
                )
                .children(standing)
                .into_any_element(),
        )
    }

    /// How the translation stands, and the way on.
    fn captions_standing(
        &self,
        view: &HighlightCaptions,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let languages = &self.highlight_form.languages;
        let bardo = self.bardo.read(cx);
        let note = |text: Text| Some(kit::note_said(text, bardo, cx).into_any_element());
        if !view.said {
            return note(Text::CaptionsNobody);
        }
        let job = view.job.as_ref();
        if let Some(job) = job.filter(|job| job.state().is_active()) {
            let says = tr(bardo, how_it_goes(job, Text::CaptionsWorking));
            return Some(self.at_work("captions", job, says, cx));
        }
        let target = view.choice.target()?;
        if !view.shown {
            return Some(
                kit::notice(Tone::Neutral, tr(bardo, Text::CaptionsHidden), cx).into_any_element(),
            );
        }
        let Some(plan) = languages.plan.as_ref().filter(|plan| plan.sentences > 0) else {
            return note(if view.dubbed == Some(target) {
                Text::CaptionsDubbed
            } else {
                Text::CaptionsReady
            });
        };
        if let Some(estimate) = &languages.ask {
            return Some(budget_question(
                "captions-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.translate_captions(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.highlight_form.languages.ask = None;
                    cx.notify();
                }),
            ));
        }
        let ended = job.map(|job| {
            let failure = job.failure().filter(|_| job.state() == JobState::Failed);
            let (tone, says) = match failure {
                Some(failure) => (
                    Tone::Danger,
                    format!(
                        "{} {}",
                        bardo.text(Text::CaptionsFailed),
                        bardo.text(making_failure(failure))
                    ),
                ),
                None if job.state() == JobState::Failed => {
                    (Tone::Danger, bardo.text(Text::CaptionsFailed).into_owned())
                }
                None => (
                    Tone::Neutral,
                    bardo.text(Text::CaptionsStopped).into_owned(),
                ),
            };
            let details = failure.map(|failure| {
                kit::details(
                    "captions-failure",
                    tr(bardo, Text::Details),
                    vec![SharedString::from(failure.detail.clone())],
                )
            });
            v_flex()
                .gap_1()
                .child(kit::notice(tone, says, cx))
                .children(details)
        });
        let sends = {
            let _writing = bardo_app::writing_with(plan.writer.clone());
            bardo.text_with(
                if view.only_opening {
                    Text::CaptionsSendsOpening
                } else {
                    Text::CaptionsSends
                },
                &[("count", &plan.sentences.to_string())],
            )
        };
        let no_key = (plan.missing_key.is_some()).then(|| {
            let _writing = bardo_app::writing_with(plan.writer.clone());
            kit::said(Tone::Warning, Text::CaptionsNoKey, bardo, cx)
        });
        let button = kit::paid(
            "translate-captions",
            tr(
                bardo,
                if view.only_opening {
                    Text::CaptionsTranslateOpening
                } else {
                    Text::CaptionsTranslate
                },
            ),
            kit::Rank::Secondary,
            usual_price(bardo, &plan.estimate),
        )
        .disabled(plan.missing_key.is_some())
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.translate_captions(BudgetConsent::Ask, window, cx)
        }));
        Some(
            v_flex()
                .gap_2()
                .children(ended)
                .child(kit::field_note(sends, cx))
                .children(no_key)
                .child(h_flex().flex_wrap().gap_2().child(button))
                .into_any_element(),
        )
    }

    /// Whom the video credits: the source's credit, or one of its own.
    fn credit_card(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let form = &self.highlight_form;
        let own = stage.video.own_credit;
        let follows = kit::checkbox(
            "highlight-credit-follows",
            tr(bardo, Text::HighlightVideoFollows),
            !own,
        )
        .on_click(cx.listener(|this, follows: &bool, _, cx| this.follow_source(*follows, cx)));
        let reads = match source_on_screen(&stage.video.credit, stage.language) {
            Some(text) => v_flex()
                .gap_1()
                .child(caption(tr(bardo, Text::HighlightVideoReads), cx))
                .child(
                    kit::well(cx)
                        .text_body()
                        .child(SharedString::from(text))
                        .children(
                            // The picture has room for a name alone.
                            [&stage.video.credit.title, &stage.video.credit.address]
                                .into_iter()
                                .filter(|_| !stage.video.credit.author.is_empty())
                                .filter(|text| !text.is_empty())
                                .map(|text| kit::field_note(text.clone(), cx).min_w_0().truncate()),
                        ),
                )
                .into_any_element(),
            None => {
                let says = if own {
                    Text::HighlightVideoOwnEmpty
                } else {
                    Text::HighlightVideoNobody
                };
                kit::note_said(says, bardo, cx).into_any_element()
            }
        };
        let fields = own.then(|| {
            v_flex().gap_3().children(
                [
                    (Text::SourceAuthor, &form.author),
                    (Text::SourceTitle, &form.title),
                    (Text::SourceAddress, &form.address),
                ]
                .map(|(label, input)| {
                    kit::field(
                        tr(bardo, label),
                        None,
                        kit::input(input).into_any_element(),
                        None,
                    )
                }),
            )
        });
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::HighlightVideoCredit)))
            .child(reads)
            .child(v_flex().gap_1().child(follows).child(kit::field_note(
                tr(
                    bardo,
                    if own {
                        Text::HighlightVideoOwnHint
                    } else {
                        Text::HighlightVideoFollowsHint
                    },
                ),
                cx,
            )))
            .children(fields)
            .into_any_element()
    }

    /// Where the credit shows, each place with its switch.
    fn places_card(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let places = stage.video.places;
        let on_screen = kit::segmented(
            "highlight-credit-screen",
            OnScreenCredit::ALL.map(|choice| tr(bardo, on_screen_name(choice))),
            OnScreenCredit::ALL
                .into_iter()
                .position(|choice| choice == places.on_screen),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(choice) = OnScreenCredit::ALL.get(*picked) {
                    this.set_places(|places| places.on_screen = *choice, cx);
                }
            }),
            cx,
        );
        let place = |id: &'static str, text: Text, on: bool, set: fn(&mut CreditPlaces, bool)| {
            kit::checkbox(id, tr(bardo, text), on).on_click(cx.listener(
                move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.set_places(|places| set(places, on), cx);
                },
            ))
        };
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::HighlightVideoPlaces)))
            .child(place(
                "highlight-credit-text",
                Text::HighlightVideoInText,
                places.in_text,
                |places, on| places.in_text = on,
            ))
            .child(kit::field(
                tr(bardo, Text::HighlightVideoOnScreen),
                None,
                on_screen.into_any_element(),
                None,
            ))
            .child(
                v_flex()
                    .gap_1()
                    .child(place(
                        "highlight-credit-card",
                        Text::HighlightVideoCard,
                        places.card,
                        |places, on| places.card = on,
                    ))
                    .child(kit::field_note(tr(bardo, Text::HighlightVideoCardHint), cx)),
            )
            .into_any_element()
    }
}

/// A voice by what was done to it, and to whom.
fn order_name(bardo: &Bardo, view: &HighlightVoice, order: Option<&VoiceOrder>) -> String {
    let Some(order) = order else {
        return bardo.text(Text::SoundVersionFilmed).into_owned();
    };
    let name = match (&order.change, &order.dub) {
        (Some(new), _) => {
            bardo.text_with(Text::SoundVersionChanged, &[("narrator", &new.narrator)])
        }
        (None, Some(dub)) => {
            let language = bardo.text(Text::ContentLanguageName(dub.language));
            bardo.text_with(Text::SoundVersionDubbed, &[("language", &language)])
        }
        (None, None) => bardo.text(Text::SoundVersionClean).into_owned(),
    };
    let person = order
        .speaker
        .and_then(|number| view.people.iter().find(|person| person.number == number));
    match person {
        Some(person) => bardo.text_with(
            Text::SoundVersionOnly,
            &[("voice", &name), ("person", &speaker_name(bardo, person))],
        ),
        None => name,
    }
}

/// Whether what comes next is finding the source's file: until then
/// cutting again fails the same way.
fn leads_to_source(stage: &HighlightStage) -> bool {
    let MakingState::Unfinished(job) = &stage.making else {
        return false;
    };
    let another = (job.as_ref())
        .and_then(|job| job.failure())
        .is_some_and(|failure| making_failure(failure) == Text::HighlightOtherFile);
    stage.source.is_some() && (stage.file_away || another)
}

pub(crate) fn on_screen_name(choice: OnScreenCredit) -> Text {
    match choice {
        OnScreenCredit::Off => Text::HighlightOnScreenOff,
        OnScreenCredit::Start => Text::HighlightOnScreenStart,
        OnScreenCredit::Throughout => Text::HighlightOnScreenThroughout,
    }
}

fn caption(text: SharedString, cx: &App) -> gpui_kit::Div {
    div()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}
