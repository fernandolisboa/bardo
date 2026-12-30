//! Overview: the open project at a glance. Its videos in progress, each
//! with the stage it is at and the step that moves it on (a button that
//! goes there), the ideas waiting for the user, and beside them the
//! project's channels, this month's spending and its narrators. What it
//! shows comes from `Bardo::overview`; this screen only lays it out.

use std::collections::HashMap;
use std::rc::Rc;

use bardo_app::bardo_domain::{BudgetLevel, RunAhead, RunState, TourId, VideoProjectId};

use bardo_app::{
    Bardo, BudgetStanding, Control, Destination, FirstAi, FirstStep, FirstStepState, FirstSteps,
    GuidePlace, NextStep, OverviewView, SettingsTab, SetupTarget, Stage, StepRank, Text,
    TourAnchor, VarietyPlace, VideoInProgress,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, Entity, EventEmitter, PathPromptOptions, ScrollHandle,
    SharedString, Task, Window, div,
};

use crate::appearance::look;
use crate::empties;
use crate::guide::{self, Begin, refs};
use crate::icons;
use crate::kit::{self, TextRoles as _, Tone};
use crate::layout;
use crate::miniatures::MiniatureLoader;
use crate::parts::{
    Action, EmptyState, Fact, FeaturedVideo, Header, Miniature, OnClick, PageRoom, ScreenParts,
    StageLine, StepRow, VideoTable, VideoTile,
};
use crate::runs_ahead::RunsMoved;
use crate::shell::tr;
use crate::variety;

/// Open a video at a stage (Edit opens the editor).
pub struct OpenVideo {
    pub video: VideoProjectId,
    pub stage: Option<Stage>,
}

/// Open a video where something it repeats is changed (#476).
pub struct OpenVarietyPlace {
    pub video: VideoProjectId,
    pub place: VarietyPlace,
}

/// Open Ideas › Themes.
pub struct OpenIdeas;

/// Open Costs, where the budgets are (#873).
pub struct OpenCosts;

/// Open Videos, on the loose videos (#341).
pub struct OpenLooseVideos;

pub struct OverviewScreen {
    bardo: Entity<Bardo>,
    view: Option<OverviewView>,
    load_failed: bool,
    /// The steps of the first use, until the first video (#902).
    first_steps: Option<FirstSteps>,
    /// The last *Skip* was not saved.
    skip_failed: bool,
    /// Why the open project's folder was not located.
    locate_error: Option<Text>,
    /// The folder dialog of *Locate…* in flight.
    locating: Option<Task<()>>,
    /// The listed videos' miniatures, made in the background (#400).
    miniatures: MiniatureLoader,
    /// The videos that run ahead or halted, by video (#506).
    runs: HashMap<VideoProjectId, RunAhead>,
    /// How many things of a video a run ahead left unseen.
    unseen: HashMap<VideoProjectId, usize>,
    /// Why the last *Continue* of a run ahead did not work.
    run_error: Option<Text>,
    /// The page's scroll, so a tour brings what it lights into view.
    scroll: ScrollHandle,
}

impl EventEmitter<RunsMoved> for OverviewScreen {}

impl EventEmitter<OpenVideo> for OverviewScreen {}
impl EventEmitter<OpenVarietyPlace> for OverviewScreen {}
impl EventEmitter<OpenIdeas> for OverviewScreen {}
impl EventEmitter<OpenLooseVideos> for OverviewScreen {}
impl EventEmitter<OpenCosts> for OverviewScreen {}

impl OverviewScreen {
    pub fn new(bardo: Entity<Bardo>, cx: &mut Context<Self>) -> Self {
        let mut screen = Self {
            bardo,
            view: None,
            load_failed: false,
            first_steps: None,
            skip_failed: false,
            locate_error: None,
            runs: HashMap::new(),
            unseen: HashMap::new(),
            run_error: None,
            scroll: ScrollHandle::new(),
            locating: None,
            miniatures: MiniatureLoader::default(),
        };
        screen.reload(cx);
        // A step done behind the screen (a plan's check that ends) shows.
        cx.observe(&screen.bardo.clone(), |this, bardo, cx| {
            if this.first_steps.is_none() {
                return;
            }
            let steps = bardo.read(cx).first_steps().ok().flatten();
            if steps != this.first_steps {
                this.reload(cx);
            }
        })
        .detach();
        screen
    }

    /// Asks for the open project's folder, found again after it moved
    /// (#335).
    fn locate(
        &mut self,
        project: bardo_app::bardo_domain::ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::LocateFolderPrompt)),
        });
        self.locate_error = None;
        self.locating = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = match asked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next().map(Ok),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(_)) => Some(Err(())),
            };
            let _ = this.update(cx, |this, cx| {
                this.locating = None;
                match picked {
                    Some(Ok(folder)) => this.at_desk(cx, move |desk| {
                        desk.locate(project, &folder)
                            .err()
                            .map(|error| error.message())
                    }),
                    Some(Err(())) => this.locate_error = Some(Text::FileDialogFailed),
                    None => {}
                }
                cx.notify();
            });
        }));
    }

    /// Locates or makes the project's folder in the background, since both
    /// read the disk (#348), then shows what went wrong, if anything.
    fn at_desk(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(bardo_app::FolderDesk) -> Option<Text> + Send + 'static,
    ) {
        let desk = self.bardo.read(cx).folder_desk();
        self.locating = Some(cx.spawn(async move |this, cx| {
            let problem = cx
                .background_executor()
                .spawn(async move { work(desk) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.locating = None;
                this.bardo.update(cx, |bardo, cx| {
                    bardo.folders_changed();
                    cx.notify();
                });
                this.locate_error = problem;
                cx.notify();
            });
        }));
    }

    /// Gives the open project, whose folder is gone for good, a new empty
    /// folder where the user picks (#348).
    fn make_new_folder(
        &mut self,
        project: bardo_app::bardo_domain::ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::NewProjectFolderPrompt)),
        });
        self.locate_error = None;
        self.locating = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = match asked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next().map(Ok),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(_)) => Some(Err(())),
            };
            let _ = this.update(cx, |this, cx| {
                this.locating = None;
                match picked {
                    Some(Ok(place)) => this.at_desk(cx, move |desk| {
                        desk.make_new(project, &place)
                            .err()
                            .map(|error| error.message())
                    }),
                    Some(Err(())) => this.locate_error = Some(Text::FileDialogFailed),
                    None => {}
                }
                cx.notify();
            });
        }));
    }

    /// The open project's folder cannot be found: what that holds back,
    /// *Locate…* and *Make a new folder here…*.
    fn folder_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let project = bardo.open_project().ok().flatten()?;
        if !bardo.unreachable_projects().contains(&project.id) {
            return None;
        }
        let folder = project.folder.as_ref()?.display().to_string();
        let id = project.id;
        Some(
            v_flex()
                .gap_2()
                .child(kit::notice(
                    Tone::Warning,
                    bardo.text_with(Text::FolderNotFoundHint, &[("folder", &folder)]),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            kit::button(
                                "overview-locate",
                                tr(bardo, Text::LocateFolder),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.locate(id, window, cx);
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "overview-make-new-folder",
                                tr(bardo, Text::NewProjectFolder),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.make_new_folder(id, window, cx);
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::NewProjectFolderHint)),
                )
                .children(
                    self.locate_error
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
                )
                .into_any_element(),
        )
    }

    /// Re-reads the open project: its videos moved on elsewhere.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.runs = self.bardo.read(cx).runs_ahead_shown();
        self.first_steps = self.bardo.read(cx).first_steps().ok().flatten();
        self.skip_failed = false;
        match self.bardo.read(cx).overview() {
            Ok(view) => {
                let videos = view.featured().into_iter().chain(view.others());
                self.unseen = self
                    .bardo
                    .read(cx)
                    .unseen_counts(videos.map(|video| video.id));
                // The featured video's first: it is the largest on screen.
                let pictures: Vec<_> = view
                    .featured()
                    .into_iter()
                    .chain(view.others())
                    .filter_map(|video| video.picture.clone())
                    .collect();
                let bardo = self.bardo.clone();
                self.miniatures
                    .want(pictures, &bardo, |this: &mut Self| &mut this.miniatures, cx);
                self.view = Some(view);
                self.load_failed = false;
            }
            Err(_) => {
                self.view = None;
                self.load_failed = true;
            }
        }
        cx.notify();
    }

    /// Whether the tour has something to show: a project with a channel,
    /// once the steps of the first use are gone.
    pub fn has_content(&self) -> bool {
        self.first_steps.is_none()
            && self
                .view
                .as_ref()
                .is_some_and(|view| !view.channels.is_empty())
    }

    /// Whether the steps of the first use are what it shows.
    pub fn shows_steps(&self) -> bool {
        self.view.is_some() && self.first_steps.is_some()
    }

    /// Puts the steps of the first use away for good.
    fn skip_steps(&mut self, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            cx.notify();
            bardo.skip_first_steps(true)
        });
        self.reload(cx);
        self.skip_failed = saved.is_err();
    }

    /// The first use (#902): what leads to the first video, each step with
    /// what was made or its one button, and under them the tour, the
    /// import and *Skip*.
    fn steps(&self, first: &FirstSteps, cx: &mut Context<Self>) -> AnyElement {
        let skip = cx.listener(|this, _: &ClickEvent, _, cx| this.skip_steps(cx));
        let open_ideas = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(OpenIdeas));
        let bardo = self.bardo.read(cx);
        let asked = |step: FirstStep| match first.state(step) {
            FirstStepState::Next => kit::Asked::from(kit::Lead::NextStep),
            FirstStepState::Done | FirstStepState::Later => kit::Asked::from(kit::Rank::Secondary),
        };
        let channel = StepRow {
            state: first.state(FirstStep::Channel),
            title: tr(bardo, Text::FirstStepsChannel),
            why: tr(bardo, Text::FirstStepsChannelWhy),
            made: first.channel().map(SharedString::from),
            action: first.channels.is_empty().then(|| Action {
                asked: asked(FirstStep::Channel),
                ..empties::first_channel(bardo)
            }),
        };
        let (why, does) = ai_step(bardo, first.ai);
        let ai = StepRow {
            state: first.state(FirstStep::Ai),
            title: tr(bardo, Text::FirstStepsAi),
            why,
            made: match first.ai {
                FirstAi::Ready(writer) => Some(SharedString::from(
                    bardo.text(Text::ProviderName(writer)).into_owned(),
                )),
                _ => None,
            },
            action: does.map(|(label, go)| {
                Action::new("first-steps-ai", tr(bardo, label), asked(FirstStep::Ai), go)
            }),
        };
        let idea = StepRow {
            state: first.state(FirstStep::Idea),
            title: tr(bardo, Text::FirstStepsIdea),
            why: match first.ideas {
                0 => tr(bardo, Text::FirstStepsIdeaWhy),
                n => SharedString::from(
                    bardo.text_with(Text::FirstStepsIdeaWaiting, &[("n", &n.to_string())]),
                ),
            },
            made: None,
            action: Some(Action::on(
                "first-steps-idea",
                tr(bardo, Text::OverviewOpenIdeas),
                asked(FirstStep::Idea),
                open_ideas,
            )),
        };
        let tour = Action::on(
            "first-steps-tour",
            tr(bardo, Text::FirstStepsTour),
            kit::Rank::Secondary,
            |_, window, cx| guide::start_tour(TourId::Welcome, window, cx),
        )
        .icon(IconName::Play);
        let import = Action::on(
            "first-steps-import",
            tr(bardo, Text::FirstStepsImport),
            kit::Rank::Quiet,
            |_, window, cx| guide::begin(Begin::Import, window, cx),
        );
        let skip = Action::on(
            "first-steps-skip",
            tr(bardo, Text::FirstStepsSkip),
            kit::Rank::Quiet,
            skip,
        )
        .tip(tr(bardo, Text::FirstStepsSkipTip));
        kit::anchor(
            TourAnchor::Control(Control::OverviewFirstSteps),
            v_flex()
                .w_full()
                .gap_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(kit::section_heading(tr(bardo, Text::FirstStepsTitle)))
                        .child(
                            div()
                                .text_body()
                                .text_color(look(cx).tokens.text2)
                                .child(tr(bardo, Text::FirstStepsWhy)),
                        ),
                )
                .child(kit::steps(vec![channel, ai, idea], cx))
                .child(
                    kit::buttons()
                        .debug_selector(|| "first-steps-under".into())
                        .child(kit::action(&tour, cx).debug_selector(|| "first-steps-tour".into()))
                        .child(
                            kit::action(&import, cx).debug_selector(|| "first-steps-import".into()),
                        )
                        .child(
                            kit::action(&skip, cx)
                                .debug_selector(|| "first-steps-skip".into())
                                .ml_auto(),
                        ),
                ),
        )
        .into_any_element()
    }

    /// What opens `video` at `stage` (`None`: where it was left).
    fn open(video: VideoProjectId, stage: Option<Stage>, cx: &mut Context<Self>) -> OnClick {
        let screen = cx.entity().downgrade();
        Rc::new(move |_, _, cx| {
            let _ = screen.update(cx, |_, cx| cx.emit(OpenVideo { video, stage }));
        })
    }

    /// What takes a halted run ahead of `video` on.
    fn run_on(video: VideoProjectId, cx: &mut Context<Self>) -> OnClick {
        let screen = cx.entity().downgrade();
        Rc::new(move |_, _, cx| {
            let _ = screen.update(cx, |this, cx| {
                this.run_error = this
                    .bardo
                    .read(cx)
                    .continue_run_ahead(video)
                    .err()
                    .map(|error| error.message());
                cx.emit(RunsMoved);
                this.reload(cx);
            });
        })
    }

    /// What to do about a halted run ahead, in the place of the stage's
    /// own state.
    fn run_advice(&self, run: &RunAhead, cx: &App) -> Option<SharedString> {
        match &run.state {
            RunState::Halted(halt) => Some(SharedString::from(
                self.bardo.read(cx).run_halt_advice(halt),
            )),
            _ => None,
        }
    }

    /// A video's facts: its channel, and its format where it says something.
    fn facts(&self, video: &VideoInProgress, cx: &App) -> Vec<Fact> {
        let bardo = self.bardo.read(cx);
        // A highlight is as long as what was cut, which no format says.
        let format = (!video.is_highlight)
            .then(|| Fact::new(tr(bardo, Text::VideoFormatName(video.format))));
        [Fact::new(video.channel_name.clone())]
            .into_iter()
            .chain(format)
            .collect()
    }

    /// A video's states, as chips: an ad says so, and a highlight.
    fn chips(&self, video: &VideoInProgress, cx: &App) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        [
            (video.is_ad, Text::OverviewAd),
            (video.is_highlight, Text::OverviewHighlight),
        ]
        .into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, text)| kit::chip(Tone::Info, tr(bardo, text), cx).into_any_element())
        .collect()
    }

    /// Where the stage of a video's next step stands, and what nobody
    /// looked at: "Clips: 7 of 14 · Unseen: 9". What the step beside it
    /// says already is left out; the stage keeps its name when `named`, where
    /// nothing else says it.
    fn stage_line(&self, video: &VideoInProgress, named: bool, cx: &App) -> Option<SharedString> {
        let bardo = self.bardo.read(cx);
        // A step to take that says as much is beside it (#880).
        let told = |status: &bardo_app::StageStatus| {
            matches!(video.next, NextStep::Do(_))
                && !self.runs.contains_key(&video.id)
                && status.note.told_by_its_step()
        };
        let stage = video.status.and_then(|status| {
            let name = bardo.text(Text::StageName(status.stage));
            if told(&status) {
                return named.then(|| name.into_owned());
            }
            Some(format!("{name}: {}", bardo.stage_note(status.note)))
        });
        let unseen = self
            .unseen
            .get(&video.id)
            .map(|n| bardo.text_with(Text::UnseenCount, &[("n", &n.to_string())]));
        let line: Vec<String> = stage.into_iter().chain(unseen).collect();
        (!line.is_empty()).then(|| SharedString::from(line.join(" · ")))
    }

    /// A video's miniature, or its placeholder until it is made.
    fn miniature(&self, video: &VideoInProgress) -> Miniature {
        self.miniatures
            .miniature(video.picture.as_ref(), video.format)
            .titled(&video.title)
    }

    /// A video's facts with its format in a word.
    fn facts_brief(&self, video: &VideoInProgress, cx: &App) -> Vec<Fact> {
        let bardo = self.bardo.read(cx);
        let format = (!video.is_highlight)
            .then(|| Fact::new(tr(bardo, Text::VideoFormatBrief(video.format))));
        [Fact::new(video.channel_name.clone())]
            .into_iter()
            .chain(format)
            .collect()
    }

    /// The video touched last (*Resume*), with the step that moves it on
    /// as the screen's one primary action and *Open video* quiet beside
    /// it.
    fn featured(
        &self,
        view: &OverviewView,
        video: &VideoInProgress,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let step = Self::open(video.id, video.next.stage(), cx);
        let open = Self::open(video.id, None, cx);
        let run_on = Self::run_on(video.id, cx);
        let run = self.runs.get(&video.id);
        let bardo = self.bardo.read(cx);
        let to_do = matches!(video.next, NextStep::Do(_));
        let mut actions = Vec::new();
        // While one runs ahead its next step is not the user's, and once it
        // halted the way on is to look at why, then to continue.
        if let Some(run) = run {
            if let RunState::Halted(halt) = &run.state {
                let ways = bardo.step_ways_out(halt).into_iter();
                actions.extend(ways.map(|way| {
                    let id = SharedString::from(format!("overview-way-{}", way.code()));
                    kit::action_to(id, way, bardo)
                }));
            }
            if run.can_continue() {
                actions.push(Action::new(
                    "overview-run-on",
                    tr(bardo, Text::RunAheadContinue),
                    kit::Rank::Secondary,
                    run_on,
                ));
            }
        } else if let StepRank::Leads(lead) = view.step_rank(video.id) {
            actions.push(
                Action::new(
                    "overview-continue",
                    tr(bardo, Text::OverviewContinue),
                    lead,
                    step,
                )
                .estimate(
                    bardo
                        .next_step_estimate(&video.next)
                        .map(SharedString::from),
                ),
            );
        }
        actions.push(Action::new(
            "overview-open",
            tr(bardo, Text::OverviewOpenVideo),
            if to_do {
                kit::Rank::Quiet
            } else {
                kit::Rank::Secondary
            },
            open,
        ));
        layout::featured_video(
            FeaturedVideo {
                caption: tr(bardo, Text::OverviewPickUp),
                miniature: self.miniature(video),
                title: SharedString::from(video.title.clone()),
                facts: self.facts(video, cx),
                chips: self.chips(video, cx),
                stages: StageLine::new(bardo, &video.stages, video.next.stage()),
                state: run
                    .and_then(|run| self.run_advice(run, cx))
                    .or_else(|| self.stage_line(video, false, cx)),
                next: SharedString::from(match run {
                    Some(run) => bardo.run_line(run),
                    None => bardo.next_step_label(&video.next),
                }),
                to_do: to_do && run.is_none(),
                actions,
                // The featured video's step is what the tour lights.
                next_anchor: Some(TourAnchor::Control(Control::OverviewNextStep)),
            },
            cx,
        )
    }

    /// A video under the featured one, as a row of the table: its
    /// miniature, its facts, its stages, its step in words and a quiet
    /// action that goes there.
    fn other(&self, ix: usize, video: &VideoInProgress, cx: &mut Context<Self>) -> VideoTile {
        let step = Self::open(video.id, video.next.stage(), cx);
        let open = Self::open(video.id, None, cx);
        let run = self.runs.get(&video.id);
        let bardo = self.bardo.read(cx);
        let to_do = matches!(video.next, NextStep::Do(_));
        let action = match run {
            // Going or halted, the video says the rest: what to do about a
            // halt, and *Continue*, need more room than a row has.
            Some(_) => Action::new(
                ("overview-other", ix),
                tr(bardo, Text::OverviewOpen),
                kit::Rank::Quiet,
                Rc::clone(&open),
            ),
            None => Action::new(
                ("overview-other", ix),
                tr(
                    bardo,
                    if to_do {
                        Text::OverviewContinue
                    } else {
                        Text::OverviewOpen
                    },
                ),
                kit::Rank::Quiet,
                step,
            )
            .estimate(
                bardo
                    .next_step_estimate(&video.next)
                    .map(SharedString::from),
            ),
        };
        let line = run.map(|run| SharedString::from(bardo.run_line(run)));
        VideoTile {
            id: ("overview-video", ix).into(),
            miniature: self.miniature(video),
            title: SharedString::from(video.title.clone()),
            facts: self.facts(video, cx),
            facts_brief: self.facts_brief(video, cx),
            chips: self.chips(video, cx),
            stages: Some(StageLine::new(bardo, &video.stages, video.next.stage())),
            state: self.stage_line(video, true, cx),
            since: None,
            waiting: Some(
                line.clone()
                    .unwrap_or_else(|| SharedString::from(bardo.next_step_label(&video.next))),
            ),
            step: Some(
                line.unwrap_or_else(|| SharedString::from(bardo.next_step_heading(&video.next))),
            ),
            next: Some(action),
            on_click: open,
        }
    }

    fn videos(
        &self,
        view: &OverviewView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let Some(featured) = view.featured() else {
            return kit::anchor(
                TourAnchor::Control(Control::OverviewVideos),
                v_flex()
                    .gap_2()
                    .child(kit::section_heading(tr(bardo, Text::OverviewPickUp)))
                    .child(
                        kit::panel(cx).child(kit::empty_state(
                            EmptyState::new(
                                icons::destination(Destination::Videos),
                                tr(bardo, Text::OverviewNoVideos),
                            )
                            .why(tr(bardo, Text::OverviewNoVideosWhy))
                            .action(Action::on(
                                "overview-open-ideas",
                                tr(bardo, Text::OverviewOpenIdeas),
                                kit::Lead::NextStep,
                                cx.listener(|_, _, _, cx| cx.emit(OpenIdeas)),
                            )),
                            cx,
                        )),
                    ),
            )
            .into_any_element();
        };
        let also = kit::section_heading(tr(bardo, Text::OverviewAlso));
        let headings = [
            tr(bardo, Text::VideoTableVideo),
            tr(bardo, Text::VideoTableStage),
            tr(bardo, Text::VideoTableNext),
        ];
        let featured = self.featured(view, featured, cx);
        let alike = self.alike(view, cx);
        let others: Vec<VideoTile> = view
            .others()
            .enumerate()
            .map(|(ix, video)| self.other(ix, video, cx))
            .collect();
        kit::anchor(
            TourAnchor::Control(Control::OverviewVideos),
            v_flex()
                .gap_2()
                .child(featured)
                .children(alike)
                .when(!others.is_empty(), |videos| {
                    videos.child(also.pt_2()).child(layout::video_table(
                        VideoTable {
                            id: "overview-videos".into(),
                            headings,
                            tiles: others,
                        },
                        window,
                        cx,
                    ))
                }),
        )
        .into_any_element()
    }

    /// The videos much like their channel's last ones, each with what
    /// repeats and the ways to change it (#476).
    fn alike(&self, view: &OverviewView, cx: &mut Context<Self>) -> Option<AnyElement> {
        if view.alike.is_empty() {
            return None;
        }
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let notices = view.alike.iter().enumerate().map(|(ix, notice)| {
            let video = notice.video;
            let screen = screen.clone();
            let alike = variety::notice(
                bardo,
                notice,
                variety::Shown {
                    id: SharedString::from(format!("overview-variety-{ix}")),
                    video: view
                        .videos
                        .iter()
                        .find(|listed| listed.id == video)
                        .map(|listed| (listed.title.clone(), listed.channel_name.clone())),
                    here: None,
                    go: Rc::new(move |place, _, cx| {
                        let _ = screen.update(cx, |_, cx| {
                            cx.emit(OpenVarietyPlace { video, place });
                        });
                    }),
                },
                cx,
            );
            kit::standing(alike, cx)
        });
        Some(
            kit::anchor(
                TourAnchor::Control(Control::OverviewVariety),
                kit::panel(cx).children(notices),
            )
            .into_any_element(),
        )
    }

    /// The ideas that wait, on one row: what waits as facts, and the way
    /// to Ideas.
    fn ideas(&self, view: &OverviewView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let n = |text: Text, n: usize| {
            SharedString::from(bardo.text_with(text, &[("n", &n.to_string())]))
        };
        let ideas = view.ideas;
        let waiting: AnyElement = if ideas.is_empty() {
            div()
                .text_body()
                .text_color(t.text2)
                .child(tr(bardo, Text::OverviewIdeasNone))
                .into_any_element()
        } else {
            let facts: Vec<Fact> = [
                (ideas.unranked, Text::OverviewIdeasUnranked),
                (ideas.ranked, Text::OverviewIdeasRanked),
                (ideas.approved_without_video, Text::OverviewIdeasOrphans),
            ]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, text)| Fact::new(n(text, count)))
            .collect();
            kit::facts(&facts, cx).into_any_element()
        };
        kit::anchor(
            TourAnchor::Control(Control::OverviewIdeas),
            kit::panel(cx).child(
                h_flex()
                    .gap_3()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_3()
                            .flex_wrap()
                            .items_center()
                            .min_w_0()
                            .child(kit::section_heading(tr(bardo, Text::OverviewIdeasTitle)))
                            .child(waiting),
                    )
                    // Without a video the way to Ideas leads the screen,
                    // over this row.
                    .children(view.featured().is_some().then(|| {
                        kit::button(
                            "overview-open-ideas",
                            tr(bardo, Text::OverviewOpenIdeas),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenIdeas)))
                    })),
            ),
        )
        .into_any_element()
    }

    /// The project beside its videos, as two panels: this month's
    /// spending, and its channels with the narrators they speak with by
    /// default.
    fn project(&self, view: &OverviewView, cx: &mut Context<Self>) -> AnyElement {
        let open_costs = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(OpenCosts));
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let label = |text: Text| {
            div()
                .text_caption()
                .text_color(t.text2)
                .font_semibold()
                .child(tr(bardo, text))
        };
        let channels = view.channels.iter().map(|channel| {
            let place = format!(
                "{} · {}",
                bardo.text(Text::ContentLanguageName(channel.details.language())),
                bardo.text(Text::CountryName(channel.details.country()))
            );
            v_flex()
                .child(
                    div()
                        .text_body()
                        .child(SharedString::from(channel.details.name().to_owned())),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(SharedString::from(place)),
                )
        });
        let narrators: Vec<AnyElement> = if view.narrators.is_empty() {
            vec![
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::OverviewNoNarrator))
                    .into_any_element(),
            ]
        } else {
            view.narrators
                .iter()
                .map(|name| {
                    div()
                        .text_body()
                        .child(SharedString::from(name.clone()))
                        .into_any_element()
                })
                .collect()
        };
        // Under the narrowest aside, so that both still fit in it.
        let side = |panel: Div| {
            panel
                .flex_1()
                .flex_basis(kit::scaled(220.))
                .min_w(kit::scaled(220.))
        };
        kit::anchor(
            TourAnchor::Control(Control::OverviewProject),
            // Side by side while they fit; beside the videos, one under the
            // other.
            h_flex()
                .flex_wrap()
                .items_start()
                .gap_3()
                .child(
                    side(kit::panel(cx))
                        .child(
                            v_flex().gap_1().child(label(Text::OverviewSpent)).child(
                                div()
                                    .debug_selector(|| "overview-spent".into())
                                    .child(crate::layout::number(bardo.money(view.spent), cx)),
                            ),
                        )
                        .child(v_flex().gap_1().items_start().children(
                            match &view.closest_budget {
                                Some(budget) => vec![
                                    label(Text::OverviewClosestBudget).into_any_element(),
                                    closest_budget(bardo, budget, cx),
                                ],
                                None => vec![
                                        div()
                                            .text_caption()
                                            .text_color(t.text2)
                                            .child(tr(bardo, Text::CostsNoBudgets))
                                            .into_any_element(),
                                    ],
                            },
                        ))
                        .child(
                            h_flex().child(
                                kit::link(
                                    "overview-open-costs",
                                    tr(bardo, Text::OverviewOpenCosts),
                                )
                                .on_click(open_costs),
                            ),
                        ),
                )
                .child(
                    side(kit::panel(cx))
                        .child(
                            v_flex()
                                .gap_1()
                                .child(label(Text::OverviewChannels))
                                .children(channels),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(label(Text::OverviewNarrators))
                                .children(narrators),
                        ),
                ),
        )
        .into_any_element()
    }
}

/// What the step of the AI says, and what its button is and does while
/// something is missing.
fn ai_step(bardo: &Bardo, ai: FirstAi) -> (SharedString, Option<(Text, OnClick)>) {
    let name = |provider| bardo.text(Text::ProviderName(provider)).into_owned();
    let go = |tab| -> OnClick {
        Rc::new(move |_, window, cx| guide::go(GuidePlace::Settings(tab), window, cx))
    };
    let (why, does) = match ai {
        FirstAi::Nothing => (
            bardo.text_with(
                Text::FirstStepsAiNothing,
                &[("engine", &name(bardo.decision_engine().provider()))],
            ),
            Some((Text::FirstStepsAiConnect, go(SettingsTab::Keys))),
        ),
        FirstAi::NotChosen(connected) => (
            bardo.text_with(Text::FirstStepsAiNotChosen, &[("name", &name(connected))]),
            Some((Text::FirstStepsAiChoose, go(SettingsTab::Work))),
        ),
        FirstAi::NoRanking { writer, missing } => (
            bardo.text_with(
                Text::FirstStepsAiNoRanking,
                &[("name", &name(writer)), ("engine", &name(missing))],
            ),
            Some((
                Text::FirstStepsAiAddKey,
                Rc::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    guide::open_setup(SetupTarget::Key(missing), window, cx);
                }) as OnClick,
            )),
        ),
        FirstAi::Ready(_) => (bardo.text(Text::FirstStepsAiReady).into_owned(), None),
    };
    (SharedString::from(why), does)
}

/// The month's budget closest to its limit: whose it is, how far along,
/// and its state from 80% on (#873).
fn closest_budget(bardo: &Bardo, budget: &BudgetStanding, cx: &App) -> AnyElement {
    let (tone, state) = match budget.level {
        BudgetLevel::Reached => (Some(Tone::Danger), Some(Text::BudgetReached)),
        BudgetLevel::Warning => (Some(Tone::Warning), Some(Text::BudgetNear)),
        BudgetLevel::Under => (None, None),
    };
    let used = bardo.text_with(
        Text::BudgetUsed,
        &[
            ("spent", &bardo.money(budget.spent)),
            ("budget", &bardo.money(budget.budget)),
            ("percent", &budget.percent.to_string()),
        ],
    );
    v_flex()
        .w_full()
        .gap_1()
        .items_start()
        .child(div().text_body().child(SharedString::from(
            bardo.paying_provider(budget.provider, budget.paid_by),
        )))
        .child(
            div()
                .text_caption()
                .text_color(look(cx).tokens.text2)
                .child(SharedString::from(used)),
        )
        .child(div().w_full().child(kit::progress(
            "overview-budget",
            budget.percent.min(100) as f32,
            tone,
            cx,
        )))
        .children(
            tone.zip(state)
                .map(|(tone, state)| kit::chip(tone, tr(bardo, state), cx)),
        )
        .into_any_element()
}

impl Render for OverviewScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.clone();
        let first_steps = self.first_steps.clone();
        let (content, aside) = match &view {
            None => (
                vec![
                    kit::notice(
                        Tone::Danger,
                        tr(self.bardo.read(cx), Text::OverviewNotLoaded),
                        cx,
                    )
                    .into_any_element(),
                ],
                Vec::new(),
            ),
            Some(_) if let Some(first) = &first_steps => (vec![self.steps(first, cx)], Vec::new()),
            // No project is open: the loose videos are under Videos.
            Some(_) if self.bardo.read(cx).loose_open() => {
                let bardo = self.bardo.read(cx);
                (
                    vec![empties::page(
                        EmptyState::new(
                            icons::destination(Destination::Overview),
                            tr(bardo, Text::EmptyNoProject),
                        )
                        .why(tr(bardo, Text::LooseOverview))
                        .action(Action::on(
                            "overview-loose-videos",
                            tr(bardo, Text::LooseOpenVideos),
                            kit::Lead::NextStep,
                            cx.listener(|_, _: &ClickEvent, _, cx| {
                                cx.emit(OpenLooseVideos);
                            }),
                        )),
                        cx,
                    )],
                    Vec::new(),
                )
            }
            // A project with no channel is not the same as no project.
            Some(view) if view.channels.is_empty() => {
                let bardo = self.bardo.read(cx);
                let here = Destination::Overview;
                let empty = if bardo.open_project().ok().flatten().is_some() {
                    empties::no_channel(bardo, here, Text::OverviewNoChannels)
                } else {
                    empties::no_project(bardo, here, Text::OverviewNoProjectWhy)
                };
                (vec![empties::page(empty, cx)], Vec::new())
            }
            Some(view) => (
                vec![self.videos(view, window, cx), self.ideas(view, cx)],
                vec![self.project(view, cx)],
            ),
        };
        let folder_notice = self.folder_notice(cx);
        let bardo = self.bardo.read(cx);
        let run_error = self
            .run_error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        let mut header = Header::place(bardo, Destination::Overview, cx);
        if first_steps.is_some() {
            header
                .help
                .explain(tr(bardo, Text::FirstStepsWhy), Some(refs::FIRST_STEPS));
        } else {
            header.help.explain(tr(bardo, Text::OverviewHint), None);
        }
        // What waits, beside the title: as many as the navigation counts. The
        // steps of the first use say it themselves.
        if let Some(view) = view
            .as_ref()
            .filter(|view| !view.channels.is_empty() && first_steps.is_none())
        {
            let n =
                |text: Text, n: usize| Fact::new(bardo.text_with(text, &[("n", &n.to_string())]));
            if !view.videos.is_empty() {
                header
                    .facts
                    .push(n(Text::NavVideosCount, view.videos.len()));
            }
            if !view.ideas.is_empty() {
                header
                    .facts
                    .push(n(Text::NavIdeasCount, view.ideas.total()));
            }
        }
        let skip_failed = self.skip_failed.then(|| {
            kit::notice(Tone::Danger, tr(bardo, Text::FirstStepsNotSaved), cx).into_any_element()
        });
        let mut parts = ScreenParts::new(header);
        parts.notices.extend(folder_notice);
        parts.notices.extend(skip_failed);
        parts.notices.extend(run_error);
        parts.content = content;
        // The videos and the project beside them, not a page to read.
        if !aside.is_empty() {
            parts.room = PageRoom::Filled;
        }
        parts.aside = aside;
        parts.scroll = Some(self.scroll.clone());
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::form_tests::screen;
    use crate::headless;

    /// The *Stage* column had a dash where the step beside it said how the
    /// stage stands (issue #975).
    #[gpui_kit::test]
    fn every_video_says_its_stage(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let make = |bardo, _: &mut Window, cx: &mut Context<OverviewScreen>| {
            let mut screen = OverviewScreen::new(bardo, cx);
            screen.reload(cx);
            screen
        };
        let (screen, cx) = screen(headless::showcase(folder.path()), make, cx);
        screen.read_with(cx, |screen, cx| {
            let videos = &screen.view.as_ref().unwrap().videos;
            let staged: Vec<_> = videos.iter().filter_map(|v| Some((v, v.status?))).collect();
            assert!(
                staged
                    .iter()
                    .any(|(_, status)| status.note.told_by_its_step())
            );
            for (video, status) in staged {
                let name = screen.bardo.read(cx).text(Text::StageName(status.stage));
                let line = screen.stage_line(video, true, cx).expect("a stage");
                assert!(line.starts_with(name.as_ref()), "{line}");
                // The one at the top names it in the stages over the line.
                let said = screen.stage_line(video, false, cx);
                assert!(said.is_none_or(|said| said != name.as_ref()));
            }
        });
    }
}
