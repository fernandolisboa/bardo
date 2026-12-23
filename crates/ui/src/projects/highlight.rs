//! The Highlight stage of a video that is a highlight (#709): the part of
//! the source it was cut from, how the cut goes, what is said in it, and
//! whom it credits and where. Cutting, crediting and the rules live in
//! `bardo_app`; this file maps them to the screen.

use bardo_app::bardo_domain::{
    CreditPlaces, Job, JobFailureKind, JobId, JobState, MakingStep, OnScreenCredit, VideoCredit,
    VideoFormat, VideoProjectId, source_on_screen,
};
use bardo_app::{
    BudgetConsent, Control, FollowingState, HighlightError, HighlightStage, JobActionError,
    MakingState, Pictured, SpendEstimate, Stage, Text, TourAnchor, making_failure,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Entity, SharedString, Subscription, Window, div};

use super::{OpenSource, ProjectsScreen, muted};
use crate::batches::BatchesMoved;
use crate::highlights::{how_it_goes, open_keys};
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::miniatures::MiniatureLoader;
use crate::shell::tr;
use crate::spend::budget_question;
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
    _typed: [Subscription; 3],
}

impl CreditForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<ProjectsScreen>) -> Self {
        let [author, title, address] =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let typed = [&author, &title, &address].map(|input| {
            cx.subscribe(input, |this: &mut ProjectsScreen, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.keep_credit(cx);
                }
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
    fn halted(&self, says: &str, first: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let asked = self.highlight_form.ask.is_some();
        let rank: kit::Asked = if first {
            kit::lead_if(!asked, kit::Lead::NextStep)
        } else {
            kit::Rank::Secondary.into()
        };
        v_flex()
            .gap_2()
            .child(kit::notice(
                Tone::Warning,
                SharedString::from(says.to_owned()),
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

    /// The Highlight stage.
    pub(super) fn highlight_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(stage) = &self.highlight else {
            return Vec::new();
        };
        let scroll = Some(&self.page_scroll);
        let lit = |anchor: TourAnchor, element: AnyElement| {
            kit::anchor_in(anchor, element, scroll).into_any_element()
        };
        let problem = self.highlight_form.problem.map(|text| {
            kit::notice(Tone::Danger, tr(self.bardo.read(cx), text), cx).into_any_element()
        });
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
        [title]
            .into_iter()
            .chain(problem)
            .chain(ask)
            .chain([
                lit(
                    TourAnchor::Control(Control::HighlightCut),
                    self.cut_card(stage, cx),
                ),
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
                kit::notice(Tone::Neutral, tr(bardo, Text::HighlightVideoNoWords), cx)
                    .into_any_element()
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
            .child(making)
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
                return Some(self.at_work(job, Text::HighlightFollowing, cx));
            }
            FollowingState::Followed { anyone, .. } => {
                let says = match anyone {
                    true => Text::HighlightFollowed,
                    false => Text::HighlightFollowedNobody,
                };
                return Some(kit::field_note(tr(bardo, says), cx).into_any_element());
            }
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
                .child(kit::notice(Tone::Neutral, tr(bardo, says), cx))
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
    fn at_work(&self, job: &Job, usual: Text, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let percent = job.progress().percent();
        let id = job.id();
        v_flex()
            .gap_1()
            .child(div().text_body().child(tr(bardo, how_it_goes(job, usual))))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(kit::progress(
                        "highlight-cut-progress",
                        f32::from(percent),
                        None,
                        cx,
                    )))
                    .child(kit::field_note(format!("{percent}%"), cx).flex_none())
                    .child(
                        kit::button(
                            "stop-highlight-cut",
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
    fn making(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> AnyElement {
        let ready = stage.making == MakingState::Ready;
        if let Some(says) = &stage.halted {
            let lost = !stage.source_there && !ready;
            let halted = (!lost).then(|| self.halted(says, !ready, cx));
            let ways = (lost || ready).then(|| self.cut_stands(stage, cx));
            return v_flex()
                .gap_3()
                .children(halted)
                .children(ways)
                .into_any_element();
        }
        self.cut_stands(stage, cx)
    }

    fn cut_stands(&self, stage: &HighlightStage, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        match &stage.making {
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
            MakingState::Ready => {
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            "edit-highlight-video",
                            tr(bardo, Text::HighlightVideoEdit),
                            kit::Lead::NextStep,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.pick_stage(Stage::Edit, cx),
                        )),
                    )
                    // The cut is ready to render as it is.
                    .child(
                        kit::button(
                            "render-highlight-video",
                            tr(bardo, Text::HighlightVideoRender),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.pick_stage(Stage::Render, cx),
                        )),
                    )
                    .into_any_element()
            }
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
                self.at_work(job, usual, cx)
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
                    .map(|_| open_keys("open-keys-to-cut", kit::Rank::Secondary, bardo));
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
        }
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
                kit::field_note(tr(bardo, says), cx).into_any_element()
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
