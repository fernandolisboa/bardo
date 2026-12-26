//! The command palette (issue #407, docs/spec/interface-styles.md,
//! "Command palette"): what *Search or go to…* lists for what was typed,
//! from where the user is.
//!
//! It reaches the actions the screen on display gives as data (its
//! header's and its toolbar's), every place of the place catalog, every
//! video of the open project, every project, the Appearance choices and,
//! once something is typed, Ask Bardo and the guide's sections.
//!
//! The palette decides nothing and pays for nothing. A row names a
//! [`CommandTarget`], and none of them starts a job: a screen's action is
//! handed back to the screen as a click on its own control
//! ([`CommandTarget::Screen`]), so whatever that control asks first (a
//! confirmation, a budget question) is asked the same; the Ask Bardo row
//! opens Ask Bardo with the question typed and not sent.
//!
//! Matching ignores case and accents, as the Guide's field does
//! ([`crate::guide::fold`]): every word typed has to be in a row's label.
//! It draws nothing.

use bardo_domain::{
    Accent, Density, InterfaceSize, ModeChoice, ProjectId, ProjectList, ThemeMode, UiStyle,
    UiTheme, VideoProjectId,
};

use crate::SettingsTab;
use crate::guide::fold;
use crate::{AppError, Bardo, CatalogPlace, Destination, GuidePlace, PlaceState, Stage, Text};

/// The most videos listed before anything is typed.
pub const COMMAND_VIDEOS_AT_REST: usize = 6;
/// The most projects listed before anything is typed.
pub const COMMAND_PROJECTS_AT_REST: usize = 6;
/// The most guide sections listed for what was typed.
pub const COMMAND_GUIDE_HITS: usize = 5;

/// The groups of the palette, in the order it lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandGroup {
    /// The actions of the screen on display.
    Screen,
    Places,
    Videos,
    Projects,
    Appearance,
    /// Ask Bardo and the guide's sections.
    Help,
}

impl CommandGroup {
    pub const ALL: [CommandGroup; 6] = [
        CommandGroup::Screen,
        CommandGroup::Places,
        CommandGroup::Videos,
        CommandGroup::Projects,
        CommandGroup::Appearance,
        CommandGroup::Help,
    ];
}

/// What a row runs. Nothing here spends: see the module's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandTarget {
    /// A click on the screen's own control: the action at this position
    /// of [`CommandGround::actions`].
    Screen(usize),
    Place(GuidePlace),
    Video(VideoProjectId),
    Project(ProjectId),
    /// *No project*: the loose videos.
    NoProject,
    /// The title bar's Appearance panel.
    AppearancePanel,
    Style(UiStyle),
    Mode(ModeChoice),
    /// A theme of the mode showing.
    Theme(UiTheme),
    Accent(Accent),
    Density(Density),
    Size(InterfaceSize),
    /// Ask Bardo, with this question typed and not sent.
    Ask(String),
    /// A page of the guide, at a section of it.
    Guide {
        page: String,
        section: Option<String>,
    },
}

/// One row of the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRow {
    pub target: CommandTarget,
    pub label: String,
    /// What stands beside the label in the quieter ink: an action's
    /// estimate, a video's channel, a guide section's page.
    pub detail: Option<String>,
    /// Why it cannot run now; such a row is listed and cannot be picked.
    pub blocked: Option<String>,
    /// The choice in use, among the Appearance choices.
    pub checked: bool,
}

impl CommandRow {
    fn new(target: CommandTarget, label: impl Into<String>) -> Self {
        Self {
            target,
            label: label.into(),
            detail: None,
            blocked: None,
            checked: false,
        }
    }

    fn detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail;
        self
    }

    fn blocked(mut self, reason: Option<String>) -> Self {
        self.blocked = reason;
        self
    }

    fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

/// A group with the rows it lists; a group with none is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSection {
    pub group: CommandGroup,
    pub rows: Vec<CommandRow>,
}

/// What the palette lists, group by group.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandList {
    pub sections: Vec<CommandSection>,
}

impl CommandList {
    /// The row at `row` of the section at `section`.
    pub fn get(&self, section: usize, row: usize) -> Option<&CommandRow> {
        self.sections.get(section)?.rows.get(row)
    }

    /// Every row, in order.
    pub fn rows(&self) -> impl Iterator<Item = &CommandRow> {
        self.sections.iter().flat_map(|section| section.rows.iter())
    }

    /// The rows of `group`; none when it is left out.
    pub fn of(&self, group: CommandGroup) -> &[CommandRow] {
        self.sections
            .iter()
            .find(|section| section.group == group)
            .map(|section| section.rows.as_slice())
            .unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }
}

/// An action the screen on display gives as data: a button of its header
/// or of its toolbar, or a row of its *more* menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScreenCommand {
    pub label: String,
    /// What running it is expected to cost or take, as its button says.
    pub estimate: Option<String>,
    /// Why it cannot run now, as its button says.
    pub disabled: Option<String>,
}

/// A stage of the open video, as its stage strip shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageOffered {
    pub stage: Stage,
    /// What a locked stage waits on, as the strip says it; `None` for a
    /// stage that can be opened.
    pub locked: Option<String>,
}

impl StageOffered {
    pub fn open(stage: Stage) -> Self {
        Self {
            stage,
            locked: None,
        }
    }
}

/// Where the user is when the palette opens. Only the window knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandGround {
    /// The place on display; `None` where the catalog has none.
    pub place: Option<GuidePlace>,
    /// The video open on Videos.
    pub video: Option<VideoProjectId>,
    /// The stages the open video shows (Brief is an ad's alone, Capture a
    /// captured narration's).
    pub stages: Vec<StageOffered>,
    /// The editor is what the window shows: it works on one video, so
    /// neither another video nor another project is offered over it.
    pub over_editor: bool,
    /// The mode showing: the chosen one, or Windows' under *Windows*.
    pub mode: ThemeMode,
    /// The screen's actions, in the order the screen gives them.
    pub actions: Vec<ScreenCommand>,
}

impl Default for CommandGround {
    fn default() -> Self {
        Self {
            place: None,
            video: None,
            stages: Vec::new(),
            over_editor: false,
            mode: ThemeMode::Light,
            actions: Vec::new(),
        }
    }
}

/// What was typed, folded, word by word.
struct Typed(Vec<Vec<char>>);

impl Typed {
    fn new(typed: &str) -> Self {
        Self(typed.split_whitespace().map(fold).collect())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How well `label` answers what was typed, best first; `None` when a
    /// word typed is not in it. Nothing typed matches everything alike.
    fn rank(&self, label: &str) -> Option<u8> {
        let label = fold(label);
        let mut worst = 0;
        for (ix, word) in self.0.iter().enumerate() {
            let at = find(&label, word)?;
            let rank = if at == 0 && ix == 0 {
                0
            } else if at == 0 || !label[at - 1].is_alphanumeric() {
                1
            } else {
                2
            };
            worst = worst.max(rank);
        }
        Some(worst)
    }

    /// `rows` that answer what was typed, the best first, otherwise in
    /// the order given.
    fn keep(&self, rows: Vec<CommandRow>) -> Vec<CommandRow> {
        self.keep_by(rows, |_| None)
    }

    /// [`Typed::keep`], where `also` gives a row another name it answers to.
    fn keep_by(
        &self,
        rows: Vec<CommandRow>,
        also: impl Fn(&CommandRow) -> Option<String>,
    ) -> Vec<CommandRow> {
        let mut kept: Vec<(u8, CommandRow)> = rows
            .into_iter()
            .filter_map(|row| {
                let other = also(&row).and_then(|name| self.rank(&name));
                let rank = self.rank(&row.label).into_iter().chain(other).min()?;
                Some((rank, row))
            })
            .collect();
        kept.sort_by_key(|(rank, _)| *rank);
        kept.into_iter().map(|(_, row)| row).collect()
    }
}

/// Where `needle` starts in `haystack`.
fn find(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

impl Bardo {
    /// What the palette lists for `typed`, from `ground`.
    ///
    /// Before anything is typed: the screen's actions, the screens that
    /// can be used now, the newest videos, the projects opened last and
    /// the way to the Appearance choices. Typing reaches the rest: every
    /// place (one that needs a project or a video that is not open says
    /// so and cannot be picked), every video, every project, each
    /// Appearance choice, Ask Bardo and the guide.
    pub fn command_list(
        &self,
        typed: &str,
        ground: &CommandGround,
    ) -> Result<CommandList, AppError> {
        let question = typed.trim();
        let typed = Typed::new(question);
        let mut sections = Vec::new();
        let mut add = |group: CommandGroup, rows: Vec<CommandRow>| {
            if !rows.is_empty() {
                sections.push(CommandSection { group, rows });
            }
        };
        add(CommandGroup::Screen, typed.keep(screen_rows(ground)));
        add(CommandGroup::Places, self.place_rows(&typed, ground)?);
        if !ground.over_editor {
            add(CommandGroup::Videos, self.video_rows(&typed, ground)?);
            add(CommandGroup::Projects, self.project_rows(&typed)?);
        }
        add(
            CommandGroup::Appearance,
            typed.keep(self.appearance_rows(typed.is_empty(), ground)),
        );
        if !typed.is_empty() {
            add(CommandGroup::Help, self.help_rows(question, ground));
        }
        Ok(CommandList { sections })
    }

    /// The places: the screens at rest, every place once something is
    /// typed. The place on display is left out, and so is a stage the
    /// open video does not show.
    fn place_rows(
        &self,
        typed: &Typed,
        ground: &CommandGround,
    ) -> Result<Vec<CommandRow>, AppError> {
        let state = PlaceState {
            project_open: self.open_project()?.is_some(),
            video_open: ground.video.is_some(),
        };
        let rows = CatalogPlace::all()
            .into_iter()
            .filter_map(|place| match place {
                CatalogPlace::EveryScreen => None,
                CatalogPlace::At(at) => Some((place, at)),
            })
            .filter(|(_, at)| Some(*at) != ground.place)
            .filter_map(|(place, at)| {
                // A stage of the open video: as its strip has it, locked
                // with what it waits on, or not there at all.
                let stage = match at {
                    GuidePlace::Stage(stage) if ground.video.is_some() => Some(
                        ground
                            .stages
                            .iter()
                            .find(|offered| offered.stage == stage)?,
                    ),
                    _ => None,
                };
                let blocked = match stage {
                    Some(stage) => stage.locked.clone(),
                    None => place
                        .availability(state)
                        .err()
                        .map(|block| self.text(block.message()).into_owned()),
                };
                let at_rest = matches!(at, GuidePlace::Screen(_)) && blocked.is_none();
                (!typed.is_empty() || at_rest).then(|| {
                    CommandRow::new(CommandTarget::Place(at), self.place_name(place))
                        .blocked(blocked)
                })
            })
            .collect();
        // What most people look for there is a key, by that name.
        let keys = CommandTarget::Place(GuidePlace::Settings(SettingsTab::Keys));
        Ok(typed.keep_by(rows, |row| {
            (row.target == keys).then(|| {
                format!(
                    "{} {}",
                    self.text(Text::DestinationName(Destination::Settings)),
                    self.text(Text::ProviderKeysTitle)
                )
            })
        }))
    }

    /// The videos of the open project, or the loose ones, newest first;
    /// the open one is left out.
    fn video_rows(
        &self,
        typed: &Typed,
        ground: &CommandGround,
    ) -> Result<Vec<CommandRow>, AppError> {
        let rows = self
            .video_list(false)?
            .into_iter()
            .filter(|video| Some(video.id) != ground.video)
            .map(|video| {
                CommandRow::new(CommandTarget::Video(video.id), video.title)
                    .detail(video.channel_name)
            })
            .collect();
        let mut rows = typed.keep(rows);
        if typed.is_empty() {
            rows.truncate(COMMAND_VIDEOS_AT_REST);
        }
        Ok(rows)
    }

    /// The projects as the switcher orders them (favorites, opened last,
    /// the rest by name) and *No project*; the open one is left out.
    fn project_rows(&self, typed: &Typed) -> Result<Vec<CommandRow>, AppError> {
        let open = self.open_project_id()?;
        let list = ProjectList::arrange(self.projects()?, "");
        let mut rows: Vec<CommandRow> = list
            .favorites
            .into_iter()
            .chain(list.recent)
            .chain(list.all)
            .filter(|project| Some(project.id) != open)
            .map(|project| {
                CommandRow::new(
                    CommandTarget::Project(project.id),
                    project.name().to_owned(),
                )
            })
            .collect();
        if typed.is_empty() {
            rows.truncate(COMMAND_PROJECTS_AT_REST);
        }
        if !self.loose_open() {
            rows.push(CommandRow::new(
                CommandTarget::NoProject,
                self.text(Text::LooseSwitcherRow),
            ));
        }
        Ok(typed.keep(rows))
    }

    /// The way to the Appearance panel and, unless `at_rest`, each choice
    /// the panel holds, the one in use checked.
    fn appearance_rows(&self, at_rest: bool, ground: &CommandGround) -> Vec<CommandRow> {
        let mut rows = vec![CommandRow::new(
            CommandTarget::AppearancePanel,
            self.text(Text::CommandAppearance),
        )];
        if at_rest {
            return rows;
        }
        let choice = |setting: Text, name: Text| {
            self.text_with(
                Text::CommandChoice,
                &[
                    ("setting", self.text(setting).as_ref()),
                    ("choice", self.text(name).as_ref()),
                ],
            )
        };
        let theme = self.ui_theme();
        rows.extend(UiStyle::ALL.iter().map(|style| {
            CommandRow::new(
                CommandTarget::Style(*style),
                choice(Text::AppearanceStyle, Text::UiStyleName(*style)),
            )
            .checked(self.ui_style() == *style)
        }));
        rows.extend(ModeChoice::ALL.into_iter().map(|mode| {
            CommandRow::new(
                CommandTarget::Mode(mode),
                choice(Text::AppearanceMode, Text::ModeChoiceName(mode)),
            )
            .checked(theme.mode == mode)
        }));
        rows.extend(UiTheme::of_mode(ground.mode).map(|of_mode| {
            CommandRow::new(
                CommandTarget::Theme(of_mode),
                choice(Text::AppearanceTheme, Text::UiThemeName(of_mode)),
            )
            .checked(theme.of_mode(ground.mode) == of_mode)
        }));
        rows.extend(Accent::all().map(|accent| {
            CommandRow::new(
                CommandTarget::Accent(accent),
                choice(Text::AppearanceAccent, Text::AccentName(accent)),
            )
            .checked(self.ui_accent() == accent)
        }));
        rows.extend(Density::ALL.into_iter().map(|density| {
            CommandRow::new(
                CommandTarget::Density(density),
                choice(Text::AppearanceDensity, Text::DensityName(density)),
            )
            .checked(self.ui_density() == density)
        }));
        rows.extend(InterfaceSize::ALL.into_iter().map(|size| {
            CommandRow::new(
                CommandTarget::Size(size),
                choice(Text::AppearanceSize, Text::InterfaceSizeName(size)),
            )
            .checked(self.ui_size() == size)
        }));
        rows
    }

    /// Ask Bardo with the question typed, then the guide's sections that
    /// answer it best.
    fn help_rows(&self, question: &str, ground: &CommandGround) -> Vec<CommandRow> {
        let mut rows = vec![
            CommandRow::new(
                CommandTarget::Ask(question.to_owned()),
                self.text_with(Text::CommandAsk, &[("question", question)]),
            )
            .detail(Some(self.text(Text::CommandAskNotSent).into_owned())),
        ];
        let guide = self.text(Text::DestinationName(Destination::Guide));
        rows.extend(
            self.guide()
                .ranked(question, ground.place)
                .into_iter()
                .take(COMMAND_GUIDE_HITS)
                .map(|hit| {
                    let (label, detail) = match hit.section_title {
                        Some(section) => (section, format!("{guide} › {}", hit.page_title)),
                        None => (hit.page_title, guide.to_string()),
                    };
                    CommandRow::new(
                        CommandTarget::Guide {
                            page: hit.page,
                            section: hit.section,
                        },
                        label,
                    )
                    .detail(Some(detail))
                }),
        );
        rows
    }
}

/// The screen's actions as rows, each naming its place in the ground.
fn screen_rows(ground: &CommandGround) -> Vec<CommandRow> {
    ground
        .actions
        .iter()
        .enumerate()
        .map(|(ix, action)| {
            CommandRow::new(CommandTarget::Screen(ix), action.label.clone())
                .detail(action.estimate.clone())
                .blocked(action.disabled.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use std::time::SystemTime;

    use bardo_domain::{
        ChannelDraft, ChannelId, Niche, ProjectDraft, Theme, ThemeIdea, ThemeRepository,
    };
    use bardo_storage::Database;

    use super::*;
    use crate::{LibraryTab, Repositories, SettingsTab, testing};

    fn app(language: &str) -> Bardo {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let repositories = Repositories::shared(
            Arc::clone(&db),
            Arc::new(bardo_storage::MemorySecretStore::default()),
        );
        Bardo::start(repositories, testing::providers(), Some(language)).unwrap()
    }

    fn start_video(app: &Bardo, channel: ChannelId, title: &str) -> VideoProjectId {
        let mut theme = Theme::suggested(
            app.profile().id,
            channel,
            Niche::new("space history").unwrap(),
            ThemeIdea::new(title, "The last signal.").unwrap(),
            SystemTime::now(),
            0,
            None,
        );
        app.themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let video = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &video).unwrap();
        video.id
    }

    fn project(app: &Bardo, name: &str) -> ProjectId {
        app.create_project(ProjectDraft {
            name: name.into(),
            ..ProjectDraft::default()
        })
        .unwrap()
        .id
    }

    fn on(place: GuidePlace) -> CommandGround {
        CommandGround {
            place: Some(place),
            ..CommandGround::default()
        }
    }

    fn labels(rows: &[CommandRow]) -> Vec<&str> {
        rows.iter().map(|row| row.label.as_str()).collect()
    }

    fn row<'a>(list: &'a CommandList, label: &str) -> &'a CommandRow {
        list.rows()
            .find(|row| row.label == label)
            .unwrap_or_else(|| panic!("no row {label}: {:?}", list.rows().collect::<Vec<_>>()))
    }

    const VIDEOS: GuidePlace = GuidePlace::Screen(Destination::Videos);

    #[test]
    fn at_rest_every_screen_lists_the_screens_usable_now_but_itself() {
        let app = app("en-US");
        let project = project(&app, "Space");
        app.switch_project(project).unwrap();
        assert!(app.open_project().unwrap().is_some());
        for place in GuidePlace::all() {
            let list = app.command_list("", &on(place)).unwrap();
            let places = list.of(CommandGroup::Places);
            let expected: Vec<String> = GuidePlace::all()
                .into_iter()
                .filter(|other| matches!(other, GuidePlace::Screen(_)) && *other != place)
                .map(|other| app.place_name(CatalogPlace::At(other)))
                .collect();
            assert_eq!(labels(places), expected, "from {}", place.code());
            assert!(places.iter().all(|row| row.blocked.is_none()));
            assert_eq!(
                labels(list.of(CommandGroup::Appearance)),
                ["Appearance…"],
                "the choices wait for typing"
            );
            assert!(list.of(CommandGroup::Help).is_empty(), "nothing asked yet");
        }
    }

    #[test]
    fn with_no_project_open_a_place_that_needs_one_says_so_when_typed() {
        let app = app("en-US");
        app.open_loose_videos().unwrap();
        let at_rest = app.command_list("", &on(VIDEOS)).unwrap();
        assert!(
            !labels(at_rest.of(CommandGroup::Places)).contains(&"Overview"),
            "not offered at rest"
        );
        let typed = app.command_list("overview", &on(VIDEOS)).unwrap();
        let overview = row(&typed, "Overview");
        assert_eq!(
            overview.blocked.as_deref(),
            Some(app.text(Text::PlaceNeedsProject).as_ref())
        );
        // What needs nothing stays in reach.
        let settings = app.command_list("settings", &on(VIDEOS)).unwrap();
        assert!(row(&settings, "Settings").blocked.is_none());
    }

    #[test]
    fn typing_reaches_tabs_and_the_stages_the_open_video_shows() {
        let app = app("en-US");
        let keys = app.command_list("api keys", &on(VIDEOS)).unwrap();
        assert_eq!(
            row(&keys, "Settings › Keys and plans").target,
            CommandTarget::Place(GuidePlace::Settings(SettingsTab::Keys))
        );
        let library = app.command_list("library narr", &on(VIDEOS)).unwrap();
        assert_eq!(
            labels(library.of(CommandGroup::Places)),
            [app.place_name(CatalogPlace::At(GuidePlace::Library(LibraryTab::Narrators)))]
        );

        // No video open: a stage says it needs one.
        let closed = app.command_list("script", &on(VIDEOS)).unwrap();
        assert_eq!(
            row(&closed, "Videos › Script").blocked.as_deref(),
            Some(app.text(Text::PlaceNeedsVideo).as_ref())
        );
        // A video open: its stages alone, the one on display left out.
        let open = CommandGround {
            place: Some(GuidePlace::Stage(Stage::Script)),
            video: Some(VideoProjectId::new()),
            stages: vec![
                StageOffered::open(Stage::Script),
                StageOffered::open(Stage::Narration),
                StageOffered {
                    stage: Stage::Scenes,
                    locked: Some("Waits for the narration".into()),
                },
            ],
            ..CommandGround::default()
        };
        let stages = app.command_list("videos ›", &open).unwrap();
        assert_eq!(
            labels(stages.of(CommandGroup::Places)),
            ["Videos › Narration", "Videos › Scenes"]
        );
        // A locked stage says what it waits on, as its strip does.
        assert_eq!(row(&stages, "Videos › Narration").blocked, None);
        assert_eq!(
            row(&stages, "Videos › Scenes").blocked.as_deref(),
            Some("Waits for the narration")
        );
    }

    #[test]
    fn matching_ignores_case_and_accents_in_the_interface_language() {
        let app = app("pt-BR");
        let ground = on(GuidePlace::Screen(Destination::Overview));
        for typed in ["configuracoes", "CONFIGURAÇÕES", "Configurações"] {
            let list = app.command_list(typed, &ground).unwrap();
            assert_eq!(
                list.of(CommandGroup::Places)[0].target,
                CommandTarget::Place(GuidePlace::Screen(Destination::Settings)),
                "{typed}"
            );
        }
        // Every word typed has to be there, in any order.
        let list = app.command_list("chaves configuracoes", &ground).unwrap();
        assert_eq!(
            list.of(CommandGroup::Places)[0].target,
            CommandTarget::Place(GuidePlace::Settings(SettingsTab::Keys))
        );
        let none = app.command_list("zzzz qqqq", &ground).unwrap();
        assert!(none.of(CommandGroup::Places).is_empty());
    }

    #[test]
    fn a_label_that_starts_with_what_was_typed_comes_first() {
        let app = app("en-US");
        let list = app
            .command_list("co", &on(GuidePlace::Screen(Destination::Overview)))
            .unwrap();
        assert_eq!(list.of(CommandGroup::Places)[0].label, "Costs");
    }

    #[test]
    fn the_screens_actions_come_first_with_their_estimate_and_their_reason() {
        let app = app("en-US");
        let ground = CommandGround {
            actions: vec![
                ScreenCommand {
                    label: "New video".into(),
                    ..ScreenCommand::default()
                },
                ScreenCommand {
                    label: "Draw the scenes".into(),
                    estimate: Some("about $1.40".into()),
                    disabled: None,
                },
                ScreenCommand {
                    label: "Render".into(),
                    estimate: None,
                    disabled: Some("Build the cut first.".into()),
                },
            ],
            ..on(VIDEOS)
        };
        let list = app.command_list("", &ground).unwrap();
        assert_eq!(list.sections[0].group, CommandGroup::Screen);
        assert_eq!(
            labels(&list.sections[0].rows),
            ["New video", "Draw the scenes", "Render"]
        );
        assert_eq!(
            row(&list, "Render").blocked.as_deref(),
            Some("Build the cut first.")
        );
        // Typing keeps each action's place among the screen's.
        let typed = app.command_list("draw", &ground).unwrap();
        assert_eq!(
            typed.of(CommandGroup::Screen),
            [CommandRow {
                target: CommandTarget::Screen(1),
                label: "Draw the scenes".into(),
                detail: Some("about $1.40".into()),
                blocked: None,
                checked: false,
            }]
        );
    }

    /// Nothing paid runs from the palette alone: a paid action's row is
    /// the click on the screen's own button, which asks what it asks, and
    /// no target the palette has starts a job.
    #[test]
    fn a_paid_action_leads_to_the_screens_own_confirmation() {
        let app = app("en-US");
        let ground = CommandGround {
            actions: vec![ScreenCommand {
                label: "Draw the scenes".into(),
                estimate: Some("about $1.40".into()),
                disabled: None,
            }],
            ..on(GuidePlace::Stage(Stage::Scenes))
        };
        for typed in ["", "draw", "scenes"] {
            let list = app.command_list(typed, &ground).unwrap();
            for row in list.rows() {
                let hands_back = match &row.target {
                    // The screen's click: its confirmation, its budget
                    // question, its disabled reason.
                    CommandTarget::Screen(ix) => ground.actions.get(*ix).is_some(),
                    // Opens Ask Bardo; asking is its own row there.
                    CommandTarget::Ask(question) => question == typed,
                    CommandTarget::Place(_)
                    | CommandTarget::Video(_)
                    | CommandTarget::Project(_)
                    | CommandTarget::NoProject
                    | CommandTarget::AppearancePanel
                    | CommandTarget::Style(_)
                    | CommandTarget::Mode(_)
                    | CommandTarget::Theme(_)
                    | CommandTarget::Accent(_)
                    | CommandTarget::Density(_)
                    | CommandTarget::Size(_)
                    | CommandTarget::Guide { .. } => true,
                };
                assert!(hands_back, "{row:?}");
            }
            let paid = row(&list, "Draw the scenes");
            assert_eq!(paid.target, CommandTarget::Screen(0));
            assert_eq!(
                paid.detail.as_deref(),
                Some("about $1.40"),
                "its price shows"
            );
        }
    }

    #[test]
    fn videos_and_projects_are_listed_but_the_open_ones_and_not_over_the_editor() {
        let app = app("en-US");
        let first = project(&app, "Space");
        let other = project(&app, "Ciência");
        app.switch_project(first).unwrap();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Space Archives".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        let apollo = start_video(&app, channel.id, "Apollo 13");
        let voyager = start_video(&app, channel.id, "Voyager");

        let list = app.command_list("", &on(VIDEOS)).unwrap();
        let mut videos = labels(list.of(CommandGroup::Videos));
        videos.sort_unstable();
        assert_eq!(videos, ["Apollo 13", "Voyager"]);
        assert_eq!(
            row(&list, "Apollo 13").detail.as_deref(),
            Some("Space Archives")
        );
        assert_eq!(
            labels(list.of(CommandGroup::Projects)),
            ["Ciência", "No project"]
        );

        // Accents fold in a project's name too.
        let typed = app.command_list("ciencia", &on(VIDEOS)).unwrap();
        assert_eq!(
            typed.of(CommandGroup::Projects)[0].target,
            CommandTarget::Project(other)
        );

        // The open video is where the user is.
        let open = CommandGround {
            video: Some(apollo),
            stages: vec![StageOffered::open(Stage::Script)],
            ..on(GuidePlace::Stage(Stage::Script))
        };
        let list = app.command_list("", &open).unwrap();
        assert_eq!(
            list.of(CommandGroup::Videos)
                .iter()
                .map(|row| &row.target)
                .collect::<Vec<_>>(),
            [&CommandTarget::Video(voyager)]
        );

        // The editor works on one video.
        let editor = CommandGround {
            over_editor: true,
            ..on(GuidePlace::Stage(Stage::Edit))
        };
        let list = app.command_list("", &editor).unwrap();
        assert!(list.of(CommandGroup::Videos).is_empty());
        assert!(list.of(CommandGroup::Projects).is_empty());
        assert!(!list.of(CommandGroup::Places).is_empty());
        // Its video's other stages are a step away, as on its strip.
        let editor = CommandGround {
            video: Some(apollo),
            stages: vec![
                StageOffered::open(Stage::Script),
                StageOffered::open(Stage::Edit),
            ],
            ..editor
        };
        let list = app.command_list("script", &editor).unwrap();
        assert_eq!(row(&list, "Videos › Script").blocked, None);
        assert!(list.of(CommandGroup::Videos).is_empty());

        // With *No project* open, it is not offered again.
        app.open_loose_videos().unwrap();
        let loose = app.command_list("", &on(VIDEOS)).unwrap();
        assert!(!labels(loose.of(CommandGroup::Projects)).contains(&"No project"));
    }

    #[test]
    fn typing_reaches_each_appearance_choice_with_the_one_in_use_checked() {
        let mut app = app("en-US");
        app.set_ui_style(UiStyle::Palco).unwrap();
        let ground = on(VIDEOS);
        let styles = app.command_list("interface style", &ground).unwrap();
        let rows = styles.of(CommandGroup::Appearance);
        assert_eq!(rows.len(), UiStyle::ALL.len(), "every style, however many");
        for (row, style) in rows.iter().zip(UiStyle::ALL) {
            assert_eq!(row.target, CommandTarget::Style(*style));
            assert_eq!(row.checked, *style == UiStyle::Palco);
        }
        assert_eq!(rows[0].label, "Interface style: Bancada");

        // The themes are those of the mode showing, as in the panel.
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ground = CommandGround { mode, ..on(VIDEOS) };
            let themes = app.command_list("theme:", &ground).unwrap();
            let offered: Vec<_> = themes
                .of(CommandGroup::Appearance)
                .iter()
                .map(|row| row.target.clone())
                .collect();
            let expected: Vec<_> = UiTheme::of_mode(mode).map(CommandTarget::Theme).collect();
            assert_eq!(offered, expected);
            assert_eq!(
                themes
                    .of(CommandGroup::Appearance)
                    .iter()
                    .filter(|row| row.checked)
                    .count(),
                1
            );
        }

        let compact = app.command_list("density compact", &ground).unwrap();
        assert_eq!(
            compact.of(CommandGroup::Appearance)[0].target,
            CommandTarget::Density(Density::Compact)
        );
        let sizes = app.command_list("interface size", &ground).unwrap();
        let offered: Vec<_> = sizes
            .of(CommandGroup::Appearance)
            .iter()
            .map(|row| (row.target.clone(), row.checked))
            .collect();
        let expected: Vec<_> = InterfaceSize::ALL
            .into_iter()
            .map(|size| (CommandTarget::Size(size), size == InterfaceSize::Standard))
            .collect();
        assert_eq!(offered, expected);
        let accents = app.command_list("accent", &ground).unwrap();
        assert_eq!(
            accents.of(CommandGroup::Appearance).len(),
            Accent::all().count()
        );
        let modes = app.command_list("mode:", &ground).unwrap();
        assert_eq!(
            modes.of(CommandGroup::Appearance).len(),
            ModeChoice::ALL.len()
        );
    }

    #[test]
    fn what_was_typed_offers_ask_bardo_unsent_and_the_guides_sections_last() {
        let app = app("en-US");
        let list = app
            .command_list("  how do I add a narrator  ", &on(VIDEOS))
            .unwrap();
        assert_eq!(
            list.sections.last().map(|section| section.group),
            Some(CommandGroup::Help)
        );
        let help = list.of(CommandGroup::Help);
        assert_eq!(
            help[0].target,
            CommandTarget::Ask("how do I add a narrator".into())
        );
        assert_eq!(help[0].label, "Ask Bardo: “how do I add a narrator”");
        assert_eq!(
            help[0].detail.as_deref(),
            Some(app.text(Text::CommandAskNotSent).as_ref())
        );
        let hits = &help[1..];
        assert!(!hits.is_empty() && hits.len() <= COMMAND_GUIDE_HITS);
        for hit in hits {
            let CommandTarget::Guide { page, section } = &hit.target else {
                panic!("{hit:?}");
            };
            let page = app.guide().page(page).expect("a page of the guide");
            if let Some(section) = section {
                assert!(page.section(section).is_some());
            }
            assert!(
                hit.detail
                    .as_deref()
                    .is_some_and(|detail| detail.starts_with("Guide"))
            );
        }
        // The same ranking as the Guide's own field, from the same place.
        let ranked = app.guide().ranked("how do I add a narrator", Some(VIDEOS));
        let CommandTarget::Guide { page, section } = &hits[0].target else {
            unreachable!()
        };
        assert_eq!((page, section), (&ranked[0].page, &ranked[0].section));
    }

    #[test]
    fn every_group_has_a_name_in_both_languages() {
        for language in ["en-US", "pt-BR"] {
            let app = app(language);
            for group in CommandGroup::ALL {
                assert!(!app.text(Text::CommandGroupName(group)).is_empty());
            }
        }
    }
}
