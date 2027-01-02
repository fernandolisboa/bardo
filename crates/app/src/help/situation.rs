//! The situation (docs/spec/ask-bardo.md, "The situation"): facts about
//! the app when a question is asked, as lines of text.
//!
//! The window passes what only it knows (the place asked from and the open
//! video); `app` reads the rest. Only facts about the state go in: counts,
//! states, kinds. Never a key, a script, a prompt, a brief, a file or its
//! path, a failure's detail, or anything read from a provider or a network
//! (a connected account's name is the network's, so it stays out too). The
//! two names that are the user's own (the open project, the open video) go
//! cut, on one line, inside tags.

use bardo_domain::{
    ExportHold, HaltReason, JobFailureKind, JobKind, Network, Provider, RenderHold, RunState,
    RunStepKind, TemplateKind, UiLanguage, VideoFormat, VideoProjectId,
};

use crate::ads::as_data;
use crate::run_ahead::RunNow;
use crate::{
    Bardo, Catalog, ConnectionState, GuidePlace, KeyState, Posts, Stage, StageState, Text,
    next_step, place_catalog::CatalogPlace,
};
use bardo_domain::{BudgetLevel, KeyPayer, TemplateSource};

/// The most characters of a name of the user's (a project, a video).
pub const MAX_NAME_CHARS: usize = 80;
/// The most failed jobs the situation lists, newest first.
pub const MAX_FAILED_JOBS: usize = 5;

/// What the project switcher shows, every state told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitcherState {
    /// A project is open; its folder can be reached or not.
    Project { folder_reachable: bool },
    /// *No project* is open: the loose videos.
    NoProject,
    /// Nothing is open: the profile has no active project (`archived` of
    /// its projects are put away).
    Nothing { archived: usize },
}

/// The open project's name and what it holds. A count Bardo could not
/// read is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFacts {
    pub name: String,
    pub channels: Option<usize>,
    pub videos: Option<usize>,
    pub products: Option<usize>,
    pub narrators: Option<usize>,
    /// Characters, places and objects of its World.
    pub world_items: Option<usize>,
    /// Kinds of template the project has its own of.
    pub own_templates: Option<usize>,
}

/// What the global library holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LibraryFacts {
    pub products: Option<usize>,
    pub narrators: Option<usize>,
    pub world_items: Option<usize>,
}

/// The open video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFacts {
    pub title: String,
    pub format: VideoFormat,
    pub ad: bool,
    /// Taken from a source video (#709).
    pub highlight: bool,
    /// A version in another language of another video.
    pub version: bool,
    /// Outside any project.
    pub loose: bool,
    pub stages: Vec<(Stage, StageState)>,
    /// The next step as the Overview words it.
    pub next: Option<String>,
    /// Its spend cap is reached.
    pub cap_reached: bool,
    /// Its latest run ahead, unless the user closed what it left.
    pub run_ahead: Option<RunFact>,
}

/// A run ahead of the open video: its last stage and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunFact {
    pub last: Stage,
    pub state: RunFactState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunFactState {
    /// Going: the step at work, or none while it waits.
    Going(Option<RunStepKind>),
    /// Halted, by the halt's kind and never its detail.
    Halted(&'static str),
    Reached,
}

/// Whether a network has an account, and whether it is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkFact {
    NoAccount,
    NotConnected,
    Connected,
    ReconnectNeeded,
}

/// Facts about the app when a question is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situation {
    pub language: UiLanguage,
    pub version: String,
    pub asked_from: Option<GuidePlace>,
    pub switcher: SwitcherState,
    pub project: Option<ProjectFacts>,
    pub library: LibraryFacts,
    pub video: Option<VideoFacts>,
    /// Every provider with a key, in settings order.
    pub app_keys: Vec<(Provider, KeyState)>,
    /// The providers the open project has its own key for.
    pub project_keys: Vec<Provider>,
    /// Every network, in order, on the open project's channels.
    pub networks: Vec<(Network, NetworkFact)>,
    pub jobs_running: usize,
    /// The last failed jobs, newest first: their kind and the kind of
    /// failure, never its detail.
    pub failed_jobs: Vec<(JobKind, JobFailureKind)>,
    /// The providers whose monthly budget is reached.
    pub budgets_reached: Vec<Provider>,
    /// The providers whose budget for the open project's own key is
    /// reached.
    pub project_budgets_reached: Vec<Provider>,
}

/// `name` as data: on one line, cut at [`MAX_NAME_CHARS`], with no tag.
pub(crate) fn name_as_data(name: &str) -> String {
    let line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = if line.chars().count() > MAX_NAME_CHARS {
        let mut cut: String = line.chars().take(MAX_NAME_CHARS - 1).collect();
        cut.push('…');
        cut
    } else {
        line
    };
    as_data(&cut)
}

fn count(n: Option<usize>) -> String {
    n.map_or_else(|| "unknown".to_owned(), |n| n.to_string())
}

fn state_words(state: StageState) -> &'static str {
    match state {
        StageState::Done => "done",
        StageState::Working => "a job is working on it",
        StageState::Attention => "waits for the user",
        StageState::Partial => "partly done",
        StageState::Optional => "optional, not started",
        StageState::Open => "not started",
        StageState::Locked => "locked until an earlier stage is done",
    }
}

/// The kind of a halt, in words.
fn halt_words(reason: &HaltReason) -> &'static str {
    match reason {
        HaltReason::SpendCap => "the next step would pass the video's spend cap",
        HaltReason::Budget { .. } => "a monthly budget is reached",
        HaltReason::NoPrice { .. } => "the next step's model has no price",
        HaltReason::MissingKey { .. } => "the next step needs a key that is not saved",
        HaltReason::CheckerNoKey { .. } => {
            "the model picked for the AI checks needs a key that is not saved"
        }
        HaltReason::CheckerGone { .. } => "the model picked for the AI checks is no longer offered",
        HaltReason::Flags { .. } => "the script it wrote has flagged statements",
        HaltReason::JobFailed => "a job it started failed",
        HaltReason::Stopped => "the user stopped it",
        HaltReason::NoStepTwice => "a step came back for the same things",
        HaltReason::Yours { .. } => "the next step is the user's to take",
        HaltReason::WorldPictures => "the World has no picture yet of something the scenes show",
        HaltReason::DraftsLost { .. } => "a clip draft it made can no longer be finished",
        HaltReason::RenderHeld { by } => match by {
            RenderHold::MissingMedia { .. } => "the cut shows clips whose files are missing",
            RenderHold::EveryFile => "a quality gate blocks the file of every network",
            RenderHold::ProductUnchecked => "a product in the scenes waits for the user's check",
            RenderHold::EndCard => "the end card waits to be composed",
            RenderHold::ToCompose => "composed scenes wait for their clip",
            RenderHold::CustomScenes => "custom scenes wait for their page or their clip",
            RenderHold::ThreeDScenes => "3D scenes wait to be set up, written or drawn",
        },
        HaltReason::ExportHeld { by } => match by {
            ExportHold::AdReview => {
                "the ad's review waits for the user to acknowledge each item, which Bardo never does"
            }
            ExportHold::NoText { .. } => "a network has no post text while others do",
            ExportHold::Texts { .. } => "a network's post text breaks its rules",
            ExportHold::Credits { .. } => "the credits of a network's post fit nowhere",
        },
        HaltReason::PostHeld { .. } => {
            "something keeps the video from every account the user chose to post to"
        }
        HaltReason::NotStarted => "the next step did not start",
        HaltReason::Gone => "there is nothing left to run ahead",
    }
}

impl Situation {
    /// The lines the request sends, with names in `texts`' language.
    pub fn lines(&self, texts: &Catalog) -> Vec<String> {
        let name = |text: Text| texts.get(text).into_owned();
        let list = |items: Vec<String>| {
            if items.is_empty() {
                "none".to_owned()
            } else {
                items.join("; ")
            }
        };
        let mut lines = vec![
            format!("Interface language: {}", self.language),
            format!("Bardo version: {}", self.version),
        ];
        lines.push(match self.asked_from {
            Some(place) => {
                let place = CatalogPlace::At(place);
                format!("Asked from: {} ({})", place.name(texts), place.code())
            }
            None => "Asked from: the Guide".to_owned(),
        });
        lines.push(format!(
            "Project switcher: {}",
            match self.switcher {
                SwitcherState::Project {
                    folder_reachable: true,
                } => "a project is open".to_owned(),
                SwitcherState::Project {
                    folder_reachable: false,
                } => "a project is open, and its folder cannot be reached".to_owned(),
                SwitcherState::NoProject => {
                    "No project is open: the user works outside any project (the loose videos)"
                        .to_owned()
                }
                SwitcherState::Nothing { archived: 0 } => {
                    "nothing is open, and there is no project yet".to_owned()
                }
                SwitcherState::Nothing { archived } =>
                    format!("nothing is open; every project is archived ({archived})"),
            }
        ));
        if let Some(project) = &self.project {
            lines.push(format!(
                "Open project: <name>{}</name>; channels: {}; videos: {}; products: {}; \
                 narrators: {}; world items: {}; kinds of template of its own: {} of {}",
                name_as_data(&project.name),
                count(project.channels),
                count(project.videos),
                count(project.products),
                count(project.narrators),
                count(project.world_items),
                count(project.own_templates),
                TemplateKind::ALL.len(),
            ));
        }
        lines.push(format!(
            "Global library: products: {}; narrators: {}; world items: {}",
            count(self.library.products),
            count(self.library.narrators),
            count(self.library.world_items),
        ));
        match &self.video {
            None => lines.push("Open video: none".to_owned()),
            Some(video) => {
                let mut kind = Vec::new();
                // A highlight is as long as what was cut, which no format says.
                if !video.highlight {
                    kind.push(name(Text::VideoFormatName(video.format)));
                }
                if video.ad {
                    kind.push("an ad".to_owned());
                }
                if video.highlight {
                    kind.push("a highlight taken from a source video".to_owned());
                }
                if video.version {
                    kind.push("a version in another language".to_owned());
                }
                if video.loose {
                    kind.push("outside any project".to_owned());
                }
                lines.push(format!(
                    "Open video: <name>{}</name>; {}",
                    name_as_data(&video.title),
                    kind.join("; ")
                ));
                lines.push(format!(
                    "Its stages: {}",
                    list(
                        video
                            .stages
                            .iter()
                            .map(|(stage, state)| format!(
                                "{} ({}): {}",
                                name(Text::StageName(*stage)),
                                stage.code(),
                                state_words(*state)
                            ))
                            .collect()
                    )
                ));
                if let Some(next) = &video.next {
                    lines.push(format!("Its next step: {}", as_data(next)));
                }
                if video.cap_reached {
                    lines.push("Its spend cap is reached".to_owned());
                }
                if let Some(run) = video.run_ahead {
                    lines.push(format!(
                        "Running ahead through {} ({}): {}",
                        name(Text::StageName(run.last)),
                        run.last.code(),
                        match run.state {
                            RunFactState::Going(Some(step)) => {
                                format!("going, at {}", step.code().replace('_', " "))
                            }
                            RunFactState::Going(None) => "going, waiting".to_owned(),
                            RunFactState::Halted(why) => format!("halted, {why}"),
                            RunFactState::Reached => "reached it".to_owned(),
                        }
                    ));
                }
            }
        }
        lines.push(format!(
            "The app's keys: {}",
            list(
                self.app_keys
                    .iter()
                    .map(|(provider, state)| format!(
                        "{}: {}",
                        name(Text::ProviderName(*provider)),
                        match state {
                            KeyState::NotSet => "not saved",
                            KeyState::Saved { .. } => "saved",
                            KeyState::Unreadable => "saved, but it could not be read",
                        }
                    ))
                    .collect()
            )
        ));
        if self.project.is_some() {
            lines.push(format!(
                "The open project's own keys: {}",
                list(
                    self.project_keys
                        .iter()
                        .map(|provider| name(Text::ProviderName(*provider)))
                        .collect()
                )
            ));
        }
        lines.push(format!(
            "Network accounts: {}",
            list(
                self.networks
                    .iter()
                    .map(|(network, fact)| format!(
                        "{}: {}",
                        name(Text::NetworkName(*network)),
                        match fact {
                            NetworkFact::NoAccount => "no account",
                            NetworkFact::NotConnected => "an account, not connected",
                            NetworkFact::Connected => "connected",
                            NetworkFact::ReconnectNeeded => "needs to connect again",
                        }
                    ))
                    .collect()
            )
        ));
        lines.push(format!("Jobs running: {}", self.jobs_running));
        lines.push(format!(
            "Jobs that failed, newest first: {}",
            list(
                self.failed_jobs
                    .iter()
                    .map(|(kind, failure)| format!(
                        "{} ({})",
                        name(Text::JobKindName(*kind)),
                        name(Text::JobFailureKindName(*failure))
                    ))
                    .collect()
            )
        ));
        if self.project.is_some() {
            lines.push(format!(
                "The open project's monthly budgets reached: {}",
                list(
                    self.project_budgets_reached
                        .iter()
                        .map(|provider| name(Text::ProviderName(*provider)))
                        .collect()
                )
            ));
        }
        lines.push(format!(
            "Monthly budgets reached: {}",
            list(
                self.budgets_reached
                    .iter()
                    .map(|provider| name(Text::ProviderName(*provider)))
                    .collect()
            )
        ));
        lines
    }

    /// Whether a project is open: what places that need one check.
    pub fn project_open(&self) -> bool {
        matches!(self.switcher, SwitcherState::Project { .. })
    }
}

impl Bardo {
    /// The situation of a question asked from `asked_from` with `video`
    /// open, as the window knows them. What cannot be read is left out
    /// or said to be unknown, never guessed.
    pub fn help_situation(
        &self,
        asked_from: Option<GuidePlace>,
        video: Option<VideoProjectId>,
    ) -> Situation {
        let open = self.open_project().ok().flatten();
        let switcher = match &open {
            Some(project) => SwitcherState::Project {
                folder_reachable: !self.unreachable_projects().contains(&project.id),
            },
            None if self.loose_open() => SwitcherState::NoProject,
            None => SwitcherState::Nothing {
                archived: self
                    .projects()
                    .map(|projects| projects.len())
                    .unwrap_or_default(),
            },
        };
        let project = open.as_ref().map(|project| {
            let id = project.id;
            let channels = self.project_channels(id).ok();
            let archived = self.archived_videos();
            let videos = channels.as_ref().and_then(|channels| {
                channels.iter().try_fold(0, |sum, channel| {
                    let videos = self.themes.projects(channel.id).ok()?;
                    Some(
                        sum + videos
                            .iter()
                            .filter(|video| !archived.contains(&video.id))
                            .count(),
                    )
                })
            });
            let own_templates = TemplateKind::ALL.into_iter().try_fold(0, |sum, kind| {
                let used = self.template_in_use(kind, Some(id)).ok()?;
                Some(sum + usize::from(used.source == TemplateSource::Project))
            });
            ProjectFacts {
                name: project.details.name().to_owned(),
                channels: channels.as_ref().map(Vec::len),
                videos,
                products: self.library_products(Some(id)).ok().map(|all| all.len()),
                narrators: self.narrators(Some(id)).ok().map(|all| all.len()),
                world_items: self.world(Some(id), false).ok().map(|all| all.len()),
                own_templates,
            }
        });
        let library = LibraryFacts {
            products: self.library_products(None).ok().map(|all| all.len()),
            narrators: self.narrators(None).ok().map(|all| all.len()),
            world_items: self.world(None, false).ok().map(|all| all.len()),
        };
        let networks = Network::ALL
            .into_iter()
            .map(|network| (network, self.network_fact(network)))
            .collect();
        let groups = self.job_groups();
        let failed_jobs = groups
            .failed
            .iter()
            .rev()
            .filter_map(|job| Some((job.kind(), job.failure()?.kind)))
            .take(MAX_FAILED_JOBS)
            .collect();
        let costs = self.costs(self.current_month()).ok();
        let budgets_reached = costs
            .as_ref()
            .map(|view| {
                view.summary()
                    .alerts
                    .into_iter()
                    .filter(|alert| {
                        alert.paid_by == KeyPayer::App && alert.level == BudgetLevel::Reached
                    })
                    .map(|alert| alert.provider)
                    .collect()
            })
            .unwrap_or_default();
        let project_budgets_reached = match (&costs, &open) {
            (Some(view), Some(project)) => view
                .project_keys
                .iter()
                .filter(|spend| {
                    spend.project == project.id && spend.level == Some(BudgetLevel::Reached)
                })
                .map(|spend| spend.provider)
                .collect(),
            _ => Vec::new(),
        };
        Situation {
            language: self.ui_language(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            asked_from,
            switcher,
            project,
            library,
            video: video.and_then(|video| self.video_facts(video)),
            app_keys: self
                .provider_keys()
                .into_iter()
                .map(|status| (status.provider, status.state))
                .collect(),
            project_keys: match &open {
                Some(project) => Provider::with_keys()
                    .filter(|provider| self.project_has_key(project.id, *provider))
                    .collect(),
                None => Vec::new(),
            },
            networks,
            jobs_running: groups.running.len(),
            failed_jobs,
            budgets_reached,
            project_budgets_reached,
        }
    }

    /// The open video's facts; `None` when it cannot be read.
    fn video_facts(&self, id: VideoProjectId) -> Option<VideoFacts> {
        let video = self.themes.project(id).ok().flatten()?;
        let details = self.video_details(&video).ok().flatten();
        let format = video.format(details.map_or(VideoFormat::default(), |d| d.format()));
        let (stages, estimates) = self.stages_of(id)?;
        let next = self.publications.publications(id).ok().map(|publications| {
            self.next_step_text(&next_step(&stages, Posts::of(&publications), &estimates))
        });
        let cap_reached = self
            .production(id)
            .ok()
            .is_some_and(|view| view.cap.is_some_and(|cap| view.spent >= cap));
        Some(VideoFacts {
            title: video.title.clone(),
            format,
            ad: video.is_ad(),
            highlight: video.is_highlight(),
            version: self.localizations.localization(id).ok().flatten().is_some(),
            loose: video.is_loose(),
            stages: stages
                .iter()
                .map(|status| (status.stage, status.state))
                .collect(),
            next,
            cap_reached,
            run_ahead: self.run_fact(id),
        })
    }

    fn run_fact(&self, video: VideoProjectId) -> Option<RunFact> {
        let view = self.run_ahead(video).ok().flatten()?;
        Some(RunFact {
            last: view.run.choices.last,
            state: match (&view.run.state, &view.now) {
                (RunState::Halted(halt), _) => RunFactState::Halted(halt_words(&halt.reason)),
                (RunState::Reached, _) => RunFactState::Reached,
                (RunState::Going, Some(RunNow::Step(step, _))) => RunFactState::Going(Some(*step)),
                (RunState::Going, Some(RunNow::Checking)) => {
                    RunFactState::Going(Some(RunStepKind::Render))
                }
                (RunState::Going, Some(RunNow::MakingThumbnail)) => {
                    RunFactState::Going(Some(RunStepKind::SaveThumbnail))
                }
                (RunState::Going, Some(RunNow::CheckingPosts)) => {
                    RunFactState::Going(Some(RunStepKind::Post))
                }
                (RunState::Going, _) => RunFactState::Going(None),
            },
        })
    }

    /// Whether `network` has an account on the open project's channels
    /// (every channel's with none open), and the best of their states.
    fn network_fact(&self, network: Network) -> NetworkFact {
        let channels = match self.open_project_id() {
            Ok(Some(_)) => self.channels().unwrap_or_default(),
            _ => self.all_channels().unwrap_or_default(),
        };
        let mut fact = NetworkFact::NoAccount;
        for channel in channels {
            let Ok(accounts) = self.network_accounts(channel.id) else {
                continue;
            };
            for account in accounts.iter().filter(|account| account.network == network) {
                let this = match self.connection_state(account) {
                    Ok(ConnectionState::Connected { .. }) => NetworkFact::Connected,
                    Ok(ConnectionState::ReconnectNeeded { .. }) => NetworkFact::ReconnectNeeded,
                    _ => NetworkFact::NotConnected,
                };
                let rank = |fact: NetworkFact| match fact {
                    NetworkFact::NoAccount => 0,
                    NetworkFact::NotConnected => 1,
                    NetworkFact::ReconnectNeeded => 2,
                    NetworkFact::Connected => 3,
                };
                if rank(this) > rank(fact) {
                    fact = this;
                }
            }
        }
        fact
    }
}
