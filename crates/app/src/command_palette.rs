//! The command palette (issue #407, docs/spec/interface-styles.md,
//! "Command palette"): what *Search or go to…* lists for what was typed,
//! from where the user is.
//!
//! It reaches the actions the screen on display gives as data (its
//! header's and its toolbar's), every entry of the navigation by its own
//! name with the places under its tabs, every other place of the place
//! catalog, every video of the open project and every idea of it that
//! waits for a decision (#1019), every project, the
//! Appearance choices and, once something is typed, Ask Bardo and the
//! guide's sections.
//!
//! What stands first is what Enter runs ([`CommandList::lit`]), so the
//! order is chosen with care (#870): before anything is typed, the open
//! video and its next step; once something is, the group whose rows
//! answer it best. A paid action stands under every other answer, and Ask
//! Bardo under everything.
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

use std::cmp::Reverse;

use bardo_domain::{
    Accent, Density, InterfaceSize, ModeChoice, ProjectId, ProjectList, ThemeId, ThemeMode,
    ThemeStatus, UiStyle, UiTheme, VideoProjectId,
};

use crate::SettingsTab;
use crate::guide::fold;
use crate::{
    AppError, Bardo, CatalogPlace, Destination, GuidePlace, NavEntry, NextStep, PlaceState, Stage,
    Text,
};

/// The most videos listed before anything is typed.
pub const COMMAND_VIDEOS_AT_REST: usize = 6;
/// The most projects listed before anything is typed.
pub const COMMAND_PROJECTS_AT_REST: usize = 6;
/// The most guide sections listed for what was typed.
pub const COMMAND_GUIDE_HITS: usize = 5;

/// The groups of the palette, in the order it lists them before anything
/// is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandGroup {
    /// The open video and its next step, before anything is typed.
    OpenVideo,
    /// The actions of the screen on display.
    Screen,
    Places,
    Videos,
    /// The ideas that wait for a decision, once something is typed.
    Ideas,
    Projects,
    Appearance,
    /// Ask Bardo and the guide's sections.
    Help,
}

impl CommandGroup {
    pub const ALL: [CommandGroup; 8] = [
        CommandGroup::OpenVideo,
        CommandGroup::Screen,
        CommandGroup::Places,
        CommandGroup::Videos,
        CommandGroup::Ideas,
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
    /// An entry of the navigation whose places show under tabs: the tab
    /// last shown, as a click on the entry opens.
    Entry(NavEntry),
    Video(VideoProjectId),
    /// An idea that waits for a decision, on *Ideas*.
    Idea(ThemeId),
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
    /// The detail is a few words that matter more than the end of a long
    /// label, which gives way to them: what an action costs, the stage a
    /// step opens, *You are here*.
    pub detail_whole: bool,
    /// Why it cannot run now; such a row is listed and cannot be picked.
    pub blocked: Option<String>,
    /// The choice in use, among the Appearance choices.
    pub checked: bool,
    /// Running it may spend.
    pub paid: bool,
}

impl CommandRow {
    fn new(target: CommandTarget, label: impl Into<String>) -> Self {
        Self {
            target,
            label: label.into(),
            detail: None,
            detail_whole: false,
            blocked: None,
            checked: false,
            paid: false,
        }
    }

    fn detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail;
        self
    }

    /// A detail the label gives way to.
    fn whole(mut self, detail: Option<String>) -> Self {
        self.detail_whole = detail.is_some();
        self.detail(detail)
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

    /// The row Enter runs until another is picked, as its section and its
    /// place there: the first that can run. While something that cannot
    /// run now answers what was typed, a row of Help is not lit by
    /// itself: the reason is on screen, and Enter opens no help nobody
    /// asked for.
    pub fn lit(&self) -> Option<(usize, usize)> {
        let (section, row) = self.sections.iter().enumerate().find_map(|(ix, held)| {
            let row = held.rows.iter().position(|row| row.blocked.is_none())?;
            Some((ix, row))
        })?;
        (section == 0 || self.sections[section].group != CommandGroup::Help)
            .then_some((section, row))
    }
}

/// An action the screen on display gives as data: a button of its header
/// or of its toolbar, or a row of its *more* menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScreenCommand {
    pub label: String,
    /// What running it is expected to cost or take, as its button says.
    pub estimate: Option<String>,
    /// Whether its button spends, even with no amount known.
    pub paid: bool,
    /// It is a row of the header's *more* menu: put away there, and not
    /// what the screen is for.
    pub in_menu: bool,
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
    /// The video open on Videos, whatever screen is on display; `None`
    /// while Videos shows its list.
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

/// How well a row answers what was typed, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    /// What was typed is its whole name. Nothing typed is this too.
    Whole,
    /// Its name starts with it.
    Start,
    /// Its words start with it.
    Word,
    /// It is somewhere in the name.
    Inside,
}

/// What was typed, folded, word by word.
struct Typed(Vec<Vec<char>>);

/// Rows with how well each answers, the best first.
type Kept = Vec<(Match, CommandRow)>;

impl Typed {
    fn new(typed: &str) -> Self {
        Self(typed.split_whitespace().map(fold).collect())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How well `label` answers what was typed; `None` when a word typed
    /// is not in it. Nothing typed matches everything alike.
    fn rank(&self, label: &str) -> Option<Match> {
        let label = fold(label);
        if self.is_empty() || label == self.0.join(&' ') {
            return Some(Match::Whole);
        }
        let mut worst = Match::Start;
        for (ix, word) in self.0.iter().enumerate() {
            let at = find(&label, word)?;
            let rank = if at == 0 && ix == 0 {
                Match::Start
            } else if at == 0 || !label[at - 1].is_alphanumeric() {
                Match::Word
            } else {
                Match::Inside
            };
            worst = worst.max(rank);
        }
        Some(worst)
    }

    /// `rows` that answer what was typed, the best first, otherwise in
    /// the order given.
    fn keep(&self, rows: Vec<CommandRow>) -> Kept {
        self.keep_by(rows, |_| Vec::new())
    }

    /// [`Typed::keep`], where `also` gives a row the other names it answers to.
    fn keep_by(&self, rows: Vec<CommandRow>, also: impl Fn(&CommandRow) -> Vec<String>) -> Kept {
        let mut kept: Kept = rows
            .into_iter()
            .filter_map(|row| {
                let others = also(&row);
                let others = others.iter().filter_map(|name| self.rank(name));
                let rank = self.rank(&row.label).into_iter().chain(others).min()?;
                Some((rank, row))
            })
            .collect();
        kept.sort_by_key(|(rank, _)| *rank);
        kept
    }
}

/// `groups`, given as they stand before anything is typed, in the order
/// they are listed: what Enter runs is never a paid action while something
/// else answers.
///
/// At rest only the screen's actions move, under the places, unless
/// `shown_leads`: one that shows on the screen can run and spends nothing.
/// What spends must not lead, nor what is put away in the *more* menu
/// (#940: *Show archived* took Enter out of the video). Once something is typed, the groups
/// with a row that can run and spends nothing come first, by how well that
/// row answers, then the others. Where two answer alike the places come
/// first: they are what the field is named for. Help stays last.
fn arrange(groups: Vec<(CommandGroup, Kept)>, typed: &Typed, shown_leads: bool) -> CommandList {
    let mut groups: Vec<_> = groups
        .into_iter()
        .filter(|(_, kept)| !kept.is_empty())
        .collect();
    let free = |kept: &Kept| {
        kept.iter()
            .filter(|(_, row)| row.blocked.is_none() && !row.paid)
            .map(|(rank, _)| *rank)
            .min()
    };
    if !typed.is_empty() {
        groups.sort_by_key(|(group, kept)| {
            let free = free(kept);
            let any = kept.iter().map(|(rank, _)| *rank).min();
            (
                *group == CommandGroup::Help,
                free.is_none(),
                free.or(any),
                *group != CommandGroup::Places,
            )
        });
    } else if let [(CommandGroup::Screen, _), (CommandGroup::Places, _), ..] = &groups[..]
        && !shown_leads
    {
        groups.swap(0, 1);
    }
    CommandList {
        sections: groups
            .into_iter()
            .map(|(group, kept)| CommandSection {
                group,
                rows: kept.into_iter().map(|(_, row)| row).collect(),
            })
            .collect(),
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
    /// Before anything is typed: the open video and its next step, the
    /// screen's actions, the navigation's entries that can be used now,
    /// the newest videos, the projects opened last and the way to the
    /// Appearance choices. Typing reaches the rest: every place (a stage
    /// that needs a video that is not open says so and cannot be picked),
    /// every video, every project, each Appearance choice, Ask Bardo and
    /// the guide.
    pub fn command_list(
        &self,
        typed: &str,
        ground: &CommandGround,
    ) -> Result<CommandList, AppError> {
        let question = typed.trim();
        let typed = Typed::new(question);
        let mut groups = Vec::new();
        if typed.is_empty() {
            let rows = self.open_video_rows(ground)?;
            groups.push((CommandGroup::OpenVideo, typed.keep(rows)));
        }
        let in_menu = |row: &CommandRow| match row.target {
            CommandTarget::Screen(ix) => ground.actions[ix].in_menu,
            _ => false,
        };
        let mut actions = typed.keep(screen_rows(ground));
        // What spends comes last; at rest, what the screen puts away in its
        // menu comes after what it shows.
        actions.sort_by_key(|(_, row)| (row.paid, typed.is_empty() && in_menu(row)));
        let shown_leads = actions
            .iter()
            .any(|(_, row)| !in_menu(row) && row.blocked.is_none() && !row.paid);
        groups.push((CommandGroup::Screen, actions));
        groups.push((CommandGroup::Places, self.place_rows(&typed, ground)?));
        if !ground.over_editor {
            groups.push((CommandGroup::Videos, self.video_rows(&typed, ground)?));
            if !typed.is_empty() {
                groups.push((CommandGroup::Ideas, typed.keep(self.idea_rows()?)));
            }
            groups.push((CommandGroup::Projects, self.project_rows(&typed)?));
        }
        groups.push((
            CommandGroup::Appearance,
            typed.keep(self.appearance_rows(typed.is_empty(), ground)),
        ));
        if !typed.is_empty() {
            let rows = self.help_rows(question, ground);
            // Ranked by the guide, not by their names.
            let rows = rows.into_iter().map(|row| (Match::Inside, row)).collect();
            groups.push((CommandGroup::Help, rows));
        }
        Ok(arrange(groups, &typed, shown_leads))
    }

    /// The way back to the open video, unless it is on display, and to
    /// the stage of its next step, unless that is. Neither starts the
    /// step: its own button does, there.
    fn open_video_rows(&self, ground: &CommandGround) -> Result<Vec<CommandRow>, AppError> {
        let Some(id) = ground.video else {
            return Ok(Vec::new());
        };
        let mut rows = Vec::new();
        if !matches!(ground.place, Some(GuidePlace::Stage(_)))
            && let Some(video) = self.themes.project(id)?
        {
            rows.push(CommandRow::new(CommandTarget::Video(id), video.title));
        }
        let next = self.video_progress(id).map(|progress| progress.next);
        if let Some(NextStep::Do(action)) = &next {
            let at = GuidePlace::Stage(action.stage);
            let offered = ground
                .stages
                .iter()
                .any(|stage| stage.stage == action.stage && stage.locked.is_none());
            if offered && ground.place != Some(at) {
                let step = self.next_step_label(&NextStep::Do(action.clone()));
                rows.push(
                    CommandRow::new(CommandTarget::Place(at), step)
                        .whole(Some(self.text(Text::StageName(action.stage)).into_owned())),
                );
            }
        }
        Ok(rows)
    }

    /// The places. At rest, the navigation's entries that can be used
    /// now, in its order: not the one on display, whose other tabs stand
    /// in its place. Once something is typed, every entry and every place
    /// but the stages the open video does not show, the one on display
    /// saying so.
    fn place_rows(&self, typed: &Typed, ground: &CommandGround) -> Result<Kept, AppError> {
        let state = PlaceState {
            project_open: self.open_project()?.is_some(),
            video_open: ground.video.is_some(),
        };
        let usable = |place: Destination| {
            CatalogPlace::At(GuidePlace::Screen(place))
                .availability(state)
                .is_ok()
        };
        let here = |place: Destination| ground.place == Some(GuidePlace::Screen(place));
        let screen = |place: Destination| {
            CommandRow::new(
                CommandTarget::Place(GuidePlace::Screen(place)),
                self.screen_name(place),
            )
        };
        if typed.is_empty() {
            let entries = Destination::SECTIONS
                .iter()
                .flat_map(|(_, entries)| entries.iter());
            let mut rows = Vec::new();
            for entry in entries {
                let places = entry.places();
                if !places.iter().all(|place| usable(*place)) {
                    continue;
                }
                if places.iter().any(|place| here(*place)) {
                    rows.extend(places.iter().filter(|p| !here(**p)).map(|p| screen(*p)));
                } else if entry.has_tabs() {
                    rows.push(self.entry_row(*entry));
                } else {
                    rows.push(screen(places[0]));
                }
            }
            let pinned = Destination::PINNED.into_iter();
            rows.extend(pinned.filter(|p| usable(*p) && !here(*p)).map(screen));
            return Ok(typed.keep(rows));
        }

        let mut rows = Vec::new();
        for place in Destination::ALL {
            // An entry with tabs, then each of them. One named as its tab
            // is not listed twice: the tab stands for both (#879).
            if let Some(entry) = place.entry()
                && entry.has_tabs()
                && entry.places()[0] == place
                && !self.names_a_tab(entry)
            {
                let within = entry.places().iter().any(|place| here(*place));
                rows.push(self.entry_row(entry).whole(self.here(within)));
            }
            // A screen is never blocked, as its entry of the navigation
            // is not: one that needs a project says so and offers it.
            rows.push(screen(place).whole(self.here(here(place))));
        }
        for place in CatalogPlace::all() {
            let at = match place {
                CatalogPlace::EveryScreen | CatalogPlace::At(GuidePlace::Screen(_)) => continue,
                CatalogPlace::At(at) => at,
            };
            // A stage of the open video: as its strip has it, locked with
            // what it waits on, or not there at all.
            let blocked = match at {
                GuidePlace::Stage(stage) if ground.video.is_some() => {
                    let offered = ground.stages.iter().find(|offered| offered.stage == stage);
                    let Some(offered) = offered else { continue };
                    offered.locked.clone()
                }
                _ => place
                    .availability(state)
                    .err()
                    .map(|block| self.text(block.message()).into_owned()),
            };
            rows.push(
                CommandRow::new(CommandTarget::Place(at), self.place_name(place))
                    .whole(self.here(ground.place == Some(at)))
                    .blocked(blocked),
            );
        }
        Ok(typed.keep_by(rows, |row| match row.target {
            // What most people look for there is a key, by that name.
            CommandTarget::Place(GuidePlace::Settings(SettingsTab::Keys)) => vec![format!(
                "{} {}",
                self.text(Text::DestinationName(Destination::Settings)),
                self.text(Text::ProviderKeysTitle)
            )],
            // A tab answers to its own name as well as an entry does, and
            // a place to the name it had before.
            CommandTarget::Place(GuidePlace::Screen(place)) => {
                [Some(Text::DestinationName(place)), former_name(place)]
                    .into_iter()
                    .flatten()
                    .map(|name| self.text(name).into_owned())
                    .collect()
            }
            _ => Vec::new(),
        }))
    }

    /// What stands beside the row of what is on display.
    fn here(&self, here: bool) -> Option<String> {
        here.then(|| self.text(Text::CommandHere).into_owned())
    }

    fn entry_row(&self, entry: NavEntry) -> CommandRow {
        CommandRow::new(
            CommandTarget::Entry(entry),
            self.text(Text::NavEntryName(entry)),
        )
    }

    /// Whether a tab of `entry` has the entry's own name.
    fn names_a_tab(&self, entry: NavEntry) -> bool {
        let name = self.text(Text::NavEntryName(entry));
        let mut places = entry.places().iter();
        places.any(|place| self.text(Text::DestinationName(*place)) == name)
    }

    /// A screen's name, under its entry's when it is a tab there: "Ideas ›
    /// Research". The tab named as its entry says it once: "Ideas".
    fn screen_name(&self, place: Destination) -> String {
        let name = self.text(Text::DestinationName(place));
        match place.entry().filter(|entry| entry.has_tabs()) {
            Some(entry) if self.text(Text::NavEntryName(entry)) != name => {
                format!("{} › {name}", self.text(Text::NavEntryName(entry)))
            }
            _ => name.into_owned(),
        }
    }

    /// The videos of the open project, or the loose ones, newest first;
    /// at rest without the open one, which stands above them.
    fn video_rows(&self, typed: &Typed, ground: &CommandGround) -> Result<Kept, AppError> {
        let shown = matches!(ground.place, Some(GuidePlace::Stage(_)));
        let rows = self
            .video_list(false)?
            .into_iter()
            .filter(|video| Some(video.id) != ground.video || !typed.is_empty())
            .map(|video| {
                let here = shown && Some(video.id) == ground.video;
                let row = CommandRow::new(CommandTarget::Video(video.id), video.title);
                if here {
                    row.whole(self.here(true))
                } else {
                    row.detail(video.channel_name)
                }
            })
            .collect();
        let mut rows = typed.keep(rows);
        if typed.is_empty() {
            rows.truncate(COMMAND_VIDEOS_AT_REST);
        }
        Ok(rows)
    }

    /// The ideas of the open project's channels that wait for a decision,
    /// newest first. An approved one is found as its video.
    fn idea_rows(&self) -> Result<Vec<CommandRow>, AppError> {
        let mut waiting = Vec::new();
        for channel in self.channels()? {
            let ideas = self.themes.themes(channel.id)?.into_iter();
            let ideas = ideas.filter(|idea| idea.status() == ThemeStatus::Suggested);
            let name = channel.details.name().to_owned();
            waiting.extend(ideas.map(|idea| (idea, name.clone())));
        }
        waiting.sort_by_key(|(idea, _)| (Reverse(idea.suggested_at), idea.position));
        Ok(waiting
            .into_iter()
            .map(|(idea, channel)| {
                CommandRow::new(CommandTarget::Idea(idea.id), idea.idea().title())
                    .detail(Some(channel))
            })
            .collect())
    }

    /// The projects as the switcher orders them (favorites, opened last,
    /// the rest by name) and *No project*; the open one is left out.
    fn project_rows(&self, typed: &Typed) -> Result<Kept, AppError> {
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

/// What `place` was called before (#879), for who still looks for that.
fn former_name(place: Destination) -> Option<Text> {
    match place {
        Destination::Themes => Some(Text::CommandFormerIdeas),
        Destination::Templates => Some(Text::CommandFormerTemplates),
        Destination::Narrators => Some(Text::CommandFormerNarrators),
        _ => None,
    }
}

/// The screen's actions as rows, each naming its place in the ground.
fn screen_rows(ground: &CommandGround) -> Vec<CommandRow> {
    ground
        .actions
        .iter()
        .enumerate()
        .map(|(ix, action)| {
            CommandRow {
                paid: action.paid,
                ..CommandRow::new(CommandTarget::Screen(ix), action.label.clone())
            }
            .whole(action.estimate.clone())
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

    /// Every entry of the navigation, by the name it shows, with the
    /// places it leads to.
    fn navigation(app: &Bardo) -> Vec<(String, Vec<Destination>)> {
        let entries = Destination::SECTIONS
            .iter()
            .flat_map(|(_, entries)| entries.iter())
            .map(|entry| {
                let name = app.text(Text::NavEntryName(*entry)).into_owned();
                (name, entry.places().to_vec())
            });
        let pinned = Destination::PINNED.iter().map(|place| {
            let name = app.text(Text::DestinationName(*place)).into_owned();
            (name, vec![*place])
        });
        entries.chain(pinned).collect()
    }

    /// What Enter runs.
    fn lit(list: &CommandList) -> Option<&CommandRow> {
        let (section, row) = list.lit()?;
        list.get(section, row)
    }

    /// What `target` opens, when it is a place of the navigation.
    fn opens(target: &CommandTarget) -> Vec<Destination> {
        match target {
            CommandTarget::Entry(entry) => entry.places().to_vec(),
            CommandTarget::Place(GuidePlace::Screen(place)) => vec![*place],
            _ => Vec::new(),
        }
    }

    const PAID: &str = "about $1.40";

    fn paid(label: &str) -> ScreenCommand {
        ScreenCommand {
            label: label.into(),
            estimate: Some(PAID.into()),
            paid: true,
            ..ScreenCommand::default()
        }
    }

    /// Issue #870: typing *Ideas* found no place, and Enter opened the help.
    #[test]
    fn the_name_of_every_entry_of_the_navigation_opens_it() {
        for language in ["en-US", "pt-BR"] {
            let app = app(language);
            let project = project(&app, "Ideas");
            let grounds = |app: &Bardo, name: &str| {
                let mut grounds = vec![
                    on(VIDEOS),
                    on(GuidePlace::Screen(Destination::Themes)),
                    on(GuidePlace::Settings(SettingsTab::Keys)),
                ];
                // The screen has actions by that name, one of them paid.
                grounds.push(CommandGround {
                    actions: vec![paid(name), paid(&format!("{name}…"))],
                    over_editor: app.loose_open(),
                    ..on(VIDEOS)
                });
                grounds
            };
            for loose in [false, true] {
                if loose {
                    app.open_loose_videos().unwrap();
                } else {
                    app.switch_project(project).unwrap();
                }
                for (name, places) in navigation(&app) {
                    let plain: String = fold(&name).into_iter().collect();
                    for typed in [name.clone(), plain, name.to_uppercase()] {
                        for ground in grounds(&app, &name) {
                            let list = app.command_list(&typed, &ground).unwrap();
                            let row = lit(&list)
                                .unwrap_or_else(|| panic!("{typed} lights nothing: {list:?}"));
                            // A tab named as its entry stands for both.
                            let named = |place: &&Destination| {
                                app.text(Text::DestinationName(**place)) == name
                            };
                            let expected = match places.iter().find(named) {
                                Some(tab) => vec![*tab],
                                None => places.clone(),
                            };
                            assert_eq!(opens(&row.target), expected, "{typed} from {ground:?}");
                            assert_eq!(row.label, name);
                            assert_eq!(list.lit(), Some((0, 0)), "{typed}: not the first row");
                        }
                    }
                    // Its tabs answer to it too, and to their own names.
                    if places.len() > 1 {
                        let list = app.command_list(&name, &on(VIDEOS)).unwrap();
                        for tab in places {
                            let tab_name = app.text(Text::DestinationName(tab)).into_owned();
                            let label = if tab_name == name {
                                name.clone()
                            } else {
                                format!("{name} › {tab_name}")
                            };
                            let target = CommandTarget::Place(GuidePlace::Screen(tab));
                            assert_eq!(row(&list, &label).target, target);
                            let own = app.command_list(&tab_name, &on(VIDEOS)).unwrap();
                            assert_eq!(lit(&own).map(|row| &row.target), Some(&target));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn what_cannot_run_never_leaves_enter_to_the_help() {
        let app = app("en-US");
        // No video open: the stage says so, and nothing is lit.
        let list = app.command_list("videos script", &on(VIDEOS)).unwrap();
        assert!(row(&list, "Videos › Script").blocked.is_some());
        assert_eq!(list.lit(), None);
        // Nothing but the help answers: it is what is left.
        let list = app.command_list("zzzz", &on(VIDEOS)).unwrap();
        assert!(matches!(
            lit(&list).map(|row| &row.target),
            Some(CommandTarget::Ask(_))
        ));
    }

    #[test]
    fn a_paid_action_is_never_first_while_something_else_answers() {
        let app = app("en-US");
        let draw = paid("Draw the scenes");
        let ground = CommandGround {
            actions: vec![draw.clone()],
            ..on(GuidePlace::Stage(Stage::Scenes))
        };
        // At rest its group stands under the places.
        let rest = app.command_list("", &ground).unwrap();
        assert_eq!(rest.sections[0].group, CommandGroup::Places);
        assert_eq!(rest.sections[1].group, CommandGroup::Screen);
        // A better answer still, and yet under the stage of that name.
        let list = app.command_list("scenes", &ground).unwrap();
        assert!(list.rows().next().is_some_and(|row| !row.paid));
        assert!(lit(&list).is_some_and(|row| !row.paid), "{list:?}");
        // Alone, it is over Ask Bardo.
        let list = app.command_list("draw the", &ground).unwrap();
        assert!(lit(&list).is_some_and(|row| row.paid), "{list:?}");

        // Beside a free one, it comes after it.
        let ground = CommandGround {
            actions: vec![
                draw,
                ScreenCommand {
                    label: "Import a scene".into(),
                    ..ScreenCommand::default()
                },
            ],
            ..ground
        };
        for typed in ["", "scene"] {
            let list = app.command_list(typed, &ground).unwrap();
            assert_eq!(
                labels(list.of(CommandGroup::Screen)),
                ["Import a scene", "Draw the scenes"]
            );
        }
        // Each still names its own place among the screen's actions.
        let list = app.command_list("", &ground).unwrap();
        assert_eq!(
            row(&list, "Draw the scenes").target,
            CommandTarget::Screen(0)
        );
    }

    #[test]
    fn at_rest_the_open_video_and_its_next_step_come_first() {
        let app = app("en-US");
        app.switch_project(project(&app, "Space")).unwrap();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Space Archives".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        let apollo = start_video(&app, channel.id, "Apollo 13");
        let ground = CommandGround {
            video: Some(apollo),
            stages: vec![
                StageOffered::open(Stage::Script),
                StageOffered::open(Stage::Edit),
            ],
            actions: vec![ScreenCommand {
                label: "New video".into(),
                ..ScreenCommand::default()
            }],
            ..on(GuidePlace::Screen(Destination::Costs))
        };
        let script = CommandTarget::Place(GuidePlace::Stage(Stage::Script));
        let list = app.command_list("", &ground).unwrap();
        assert_eq!(list.sections[0].group, CommandGroup::OpenVideo);
        assert_eq!(
            labels(&list.sections[0].rows),
            ["Apollo 13", "Next step: write the script"]
        );
        assert_eq!(
            list.sections[0].rows[0].target,
            CommandTarget::Video(apollo)
        );
        let step = &list.sections[0].rows[1];
        assert_eq!(step.target, script, "it opens the stage and starts nothing");
        assert_eq!(step.detail.as_deref(), Some("Script"));
        assert!(step.detail_whole, "a long step gives way to its stage");
        assert!(list.of(CommandGroup::Videos).is_empty(), "not twice");

        // On the video, its next step alone; on that stage, neither.
        let at = |place| CommandGround {
            place: Some(GuidePlace::Stage(place)),
            ..ground.clone()
        };
        let list = app.command_list("", &at(Stage::Edit)).unwrap();
        assert_eq!(
            labels(list.of(CommandGroup::OpenVideo)),
            ["Next step: write the script"]
        );
        let list = app.command_list("", &at(Stage::Script)).unwrap();
        assert!(list.of(CommandGroup::OpenVideo).is_empty());

        // Typed, it is a video as any other, and its stages are in reach
        // from any screen.
        let list = app.command_list("apollo", &ground).unwrap();
        assert_eq!(lit(&list).unwrap().target, CommandTarget::Video(apollo));
        let list = app.command_list("script", &ground).unwrap();
        assert_eq!(lit(&list).unwrap().target, script);
        let list = app.command_list("apollo", &at(Stage::Edit)).unwrap();
        assert_eq!(
            row(&list, "Apollo 13").detail.as_deref(),
            Some("You are here")
        );
    }

    const VIDEOS: GuidePlace = GuidePlace::Screen(Destination::Videos);

    #[test]
    fn at_rest_every_screen_lists_the_navigations_entries_but_itself() {
        let app = app("en-US");
        let project = project(&app, "Space");
        app.switch_project(project).unwrap();
        assert!(app.open_project().unwrap().is_some());
        for place in GuidePlace::all() {
            let list = app.command_list("", &on(place)).unwrap();
            let places = list.of(CommandGroup::Places);
            let expected: Vec<String> = navigation(&app)
                .into_iter()
                .flat_map(|(label, places)| {
                    let here = places
                        .iter()
                        .any(|other| GuidePlace::Screen(*other) == place);
                    if !here {
                        return vec![label];
                    }
                    // The entry on display gives way to its other tabs.
                    places
                        .iter()
                        .filter(|other| GuidePlace::Screen(**other) != place)
                        .map(|other| {
                            let name = app.text(Text::DestinationName(*other));
                            if name == label {
                                return label.clone();
                            }
                            format!("{label} › {name}")
                        })
                        .collect()
                })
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
    fn with_no_project_open_a_screen_opens_when_typed_and_a_setting_says_why_not() {
        let app = app("en-US");
        app.open_loose_videos().unwrap();
        let at_rest = app.command_list("", &on(VIDEOS)).unwrap();
        assert!(
            !labels(at_rest.of(CommandGroup::Places)).contains(&"Overview"),
            "not offered at rest"
        );
        // Typed, it opens as from the navigation: the screen says what it
        // needs and offers it.
        let typed = app.command_list("overview", &on(VIDEOS)).unwrap();
        assert_eq!(row(&typed, "Overview").blocked, None);
        let typed = app.command_list("this project", &on(VIDEOS)).unwrap();
        assert_eq!(
            row(&typed, "Settings › This project").blocked.as_deref(),
            Some(app.text(Text::PlaceNeedsProject).as_ref())
        );
        // What needs nothing stays in reach.
        let settings = app.command_list("settings", &on(VIDEOS)).unwrap();
        assert!(row(&settings, "Settings").blocked.is_none());
    }

    /// Issue #879: each place has one name, and the search still finds the
    /// ones it had before.
    #[test]
    fn a_place_answers_to_the_name_it_had_before() {
        for (language, former) in [
            ("en-US", ["Themes", "Templates", "Personas"]),
            ("pt-BR", ["Temas", "Templates", "personas"]),
        ] {
            let app = app(language);
            let project = project(&app, "Channel");
            app.switch_project(project).unwrap();
            let places = [
                Destination::Themes,
                Destination::Templates,
                Destination::Narrators,
            ];
            for (typed, place) in former.into_iter().zip(places) {
                let list = app.command_list(typed, &on(VIDEOS)).unwrap();
                let row = lit(&list).unwrap_or_else(|| panic!("{typed} lights nothing"));
                assert_eq!(opens(&row.target), [place], "{typed}");
                assert_eq!(row.label, app.text(Text::DestinationName(place)));
            }
        }
    }

    /// The list says a tab named as its entry once.
    #[test]
    fn ideas_is_listed_once_and_never_under_itself() {
        for language in ["en-US", "pt-BR"] {
            let app = app(language);
            let project = project(&app, "Channel");
            app.switch_project(project).unwrap();
            let name = app.text(Text::NavEntryName(NavEntry::Ideas)).into_owned();
            let research = on(GuidePlace::Screen(Destination::Research));
            for typed in ["", &name] {
                let list = app.command_list(typed, &research).unwrap();
                let places = labels(list.of(CommandGroup::Places));
                let ideas = places.iter().filter(|label| **label == name);
                assert_eq!(ideas.count(), 1, "{typed:?}: {places:?}");
                assert!(!places.contains(&format!("{name} › {name}").as_str()));
            }
        }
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
        // A video open: its stages alone, the one on display saying so.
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
            ["Videos › Script", "Videos › Narration", "Videos › Scenes"]
        );
        assert_eq!(
            row(&stages, "Videos › Script").detail.as_deref(),
            Some("You are here")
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
                paid("Draw the scenes"),
                ScreenCommand {
                    label: "Render".into(),
                    disabled: Some("Build the cut first.".into()),
                    ..ScreenCommand::default()
                },
            ],
            ..on(VIDEOS)
        };
        let list = app.command_list("", &ground).unwrap();
        assert_eq!(list.sections[0].group, CommandGroup::Screen);
        assert_eq!(
            labels(&list.sections[0].rows),
            ["New video", "Render", "Draw the scenes"]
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
                detail: Some(PAID.into()),
                detail_whole: true,
                blocked: None,
                checked: false,
                paid: true,
            }]
        );
    }

    /// Issue #940: on a video at its next step's stage the first row was
    /// *Show archived*, of the *more* menu, and Enter left the video.
    #[test]
    fn at_rest_a_row_of_the_more_menu_never_leads_while_a_place_can() {
        let app = app("en-US");
        let menu = |label: &str| ScreenCommand {
            label: label.into(),
            in_menu: true,
            ..ScreenCommand::default()
        };
        let mut ground = CommandGround {
            actions: vec![menu("Show archived"), paid("Generate narration")],
            ..on(GuidePlace::Stage(Stage::Narration))
        };
        let list = app.command_list("", &ground).unwrap();
        assert_eq!(list.sections[0].group, CommandGroup::Places);
        assert_eq!(list.sections[1].group, CommandGroup::Screen);
        // What shows on the screen still leads, over the menu's.
        ground.actions.push(ScreenCommand {
            label: "Import recording".into(),
            ..ScreenCommand::default()
        });
        let list = app.command_list("", &ground).unwrap();
        assert_eq!(list.sections[0].group, CommandGroup::Screen);
        assert_eq!(
            labels(&list.sections[0].rows),
            ["Import recording", "Show archived", "Generate narration"]
        );
        // Typed, it is found as before.
        let typed = app.command_list("archived", &ground).unwrap();
        assert_eq!(typed.sections[0].rows[0].label, "Show archived");
    }

    /// Nothing paid runs from the palette alone: a paid action's row is
    /// the click on the screen's own button, which asks what it asks, and
    /// no target the palette has starts a job.
    #[test]
    fn a_paid_action_leads_to_the_screens_own_confirmation() {
        let app = app("en-US");
        let ground = CommandGround {
            actions: vec![paid("Draw the scenes")],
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
                    | CommandTarget::Entry(_)
                    | CommandTarget::Video(_)
                    | CommandTarget::Idea(_)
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
            assert_eq!(paid.detail.as_deref(), Some(PAID), "its price shows");
        }
    }

    #[test]
    fn an_idea_that_waits_is_found_by_its_title_and_never_leaves_enter_to_the_help() {
        let app = app("en-US");
        project(&app, "Space");
        let channel = app
            .create_channel(ChannelDraft {
                name: "Space Archives".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        let video = start_video(&app, channel.id, "The probe that woke up");
        let idea = |title: &str, position| {
            Theme::suggested(
                app.profile().id,
                channel.id,
                Niche::new("deep sea").unwrap(),
                ThemeIdea::new(title, "An angle.").unwrap(),
                SystemTime::now(),
                position,
                None,
            )
        };
        let waits = idea("O silêncio da sonda", 0);
        let mut discarded = idea("O silêncio do mar", 1);
        discarded.discard().unwrap();
        (app.themes.save_themes(&[waits.clone(), discarded])).unwrap();

        // Nothing is listed before anything is typed.
        let list = app.command_list("", &on(VIDEOS)).unwrap();
        assert!(list.of(CommandGroup::Ideas).is_empty());

        for typed in ["O silêncio da sonda", "silencio"] {
            let list = app.command_list(typed, &on(VIDEOS)).unwrap();
            let rows = list.of(CommandGroup::Ideas);
            assert_eq!(labels(rows), ["O silêncio da sonda"], "{typed}");
            assert_eq!(rows[0].detail.as_deref(), Some("Space Archives"));
            let target = CommandTarget::Idea(waits.id);
            assert_eq!(lit(&list).map(|row| &row.target), Some(&target), "{typed}");
        }
        // An approved one is its video.
        let list = app.command_list("probe that woke", &on(VIDEOS)).unwrap();
        assert!(list.of(CommandGroup::Ideas).is_empty());
        assert_eq!(
            lit(&list).map(|row| &row.target),
            Some(&CommandTarget::Video(video))
        );
        // The editor works on one video.
        let editor = CommandGround {
            over_editor: true,
            ..on(GuidePlace::Stage(Stage::Edit))
        };
        let list = app.command_list("silencio", &editor).unwrap();
        assert!(list.of(CommandGroup::Ideas).is_empty());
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
