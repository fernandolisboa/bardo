//! A file of journeys, as `e2e/qa/journeys/README.md` explains it. The same
//! types go to the runner as JSON, names in the run's language.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use super::plan::RUN_MINUTES;
use crate::plants::{FILE, InFile, Plants};

/// One seed and the journeys on it, in order: a later one finds what an
/// earlier one made.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// The file's name without `.toml`.
    #[serde(skip)]
    pub name: String,
    pub about: String,
    pub seed: Seed,
    /// `bardo-e2e` commands run after the seed, before Bardo opens.
    #[serde(default)]
    pub prepare: Vec<Vec<String>>,
    /// The recordings that answer, in the order they are tried
    /// (`bardo-e2e cassettes pack`).
    #[serde(default)]
    pub cassettes: Vec<String>,
    /// What Bardo asks in its own time (a post's numbers, an account read
    /// again): answered after `cassettes`, and not missed when it is not
    /// asked.
    #[serde(default)]
    pub upkeep: Vec<String>,
    /// Off for journeys whose result no look changes: they run once.
    #[serde(default = "yes")]
    pub every_look: bool,
    /// With `every_look = false`, the first look of all (light, Bancada) in
    /// every pass: for steps that go by where words are on the page.
    #[serde(default)]
    pub first_look: bool,
    /// Leaves the tour's offer on screen, for journeys about it; it is put
    /// away as Bardo opens otherwise.
    #[serde(default)]
    pub leave_offers: bool,
    /// What Windows' environment says to Bardo beside what it says here: a
    /// OneDrive that syncs a folder. Values take a path's places.
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    /// How long one run takes, when its steps do not tell (a long render).
    pub minutes: Option<u32>,
    #[serde(default)]
    pub window: Window,
    /// The runner's own proof only: the run must go wrong, saying this.
    pub must_go_wrong: Option<String>,
    /// The calibration set only: the one look it runs in.
    pub look: Option<OneLook>,
    pub journey: Vec<Journey>,
    /// The calibration set its journeys are of (`e2e/qa/calibration`).
    #[serde(skip)]
    pub plants: Option<Plants>,
    /// The runner's own proof (`e2e/qa/runner`), which every round plays.
    #[serde(skip)]
    pub always: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
/// A theme of that kind, or the language or the window.
#[serde(rename_all = "kebab-case")]
pub enum OneLook {
    Light,
    Dark,
    Terminal,
    Contrast,
    #[serde(rename = "pt-BR")]
    Portuguese,
    Narrow,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Seed {
    /// A Bardo never opened, in the look it chooses itself.
    FirstStart,
    /// A Bardo opened before, with nothing in it.
    Empty,
    /// `bardo-e2e seed-showcase`.
    Showcase,
}

/// The window's inner size in pixels at 100%, and the desktop around it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Window {
    pub width: u32,
    pub height: u32,
    /// Windows' display scale, in percent.
    pub scale: u32,
    /// A keyboard layout's id (`00010416` is ABNT2).
    pub keyboard: Option<String>,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            width: 1000,
            height: 700,
            scale: 100,
            keyboard: None,
        }
    }
}

/// Starts with Bardo just opened.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journey {
    pub id: String,
    pub about: String,
    /// The runner's own proof only: this journey must stop, or a check of
    /// it break, saying this.
    pub must_stop: Option<String>,
    /// Looks the whole journey is for or not for, as a step's.
    #[serde(default, skip_serializing)]
    pub only_in: Vec<String>,
    #[serde(default, skip_serializing)]
    pub not_in: Vec<String>,
    pub step: Vec<Step>,
    /// The defects Bardo is opened with, in a planted run.
    #[serde(skip_deserializing)]
    pub plants: Vec<serde_json::Value>,
    /// The defects of the files it leaves the reviewers.
    #[serde(skip_deserializing)]
    pub in_files: Vec<InFile>,
}

/// One thing a user does, or a wait (no action).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The step in words, for the report.
    #[serde(rename = "do")]
    pub what: String,

    pub click: Option<Target>,
    pub double_click: Option<Target>,
    pub right_click: Option<Target>,
    /// A click with Shift held.
    pub shift_click: Option<Target>,
    pub hover: Option<Target>,
    /// How far from the middle of what is clicked or pointed at, right and down: for what
    /// has no place in the tree, as a link inside a text of the Guide.
    pub away: Option<[i32; 2]>,
    /// The same click or key once more after so many seconds, with no look at
    /// the screen between: what plays is paused where the journey says.
    pub again: Option<f64>,
    /// What it waits for passes by (a job at work): its picture is taken at
    /// once, not when the screen stands still.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passes: bool,
    pub drag: Option<Drag>,
    pub wheel: Option<Wheel>,
    /// `ctrl+k`, `enter`, `shift+tab`.
    pub press: Option<String>,
    /// Text for what has the keyboard.
    #[serde(rename = "type")]
    pub text: Option<String>,
    pub fill: Option<Fill>,
    /// Scan codes of keys, for a keyboard layout: `27`, `shift+28`,
    /// `altgr+03`.
    pub places: Option<Vec<String>>,
    /// Answers Windows' own file window with a path.
    pub choose_file: Option<String>,
    pub bardo: Option<Life>,
    /// A `bardo-e2e` command. Bardo must be closed.
    pub harness: Option<Vec<String>>,
    /// A `bardo-e2e` command run beside Bardo, open or not: what happens
    /// around it (the clock, the network's page, a file that goes).
    pub beside: Option<Vec<String>>,
    pub resize: Option<[u32; 2]>,

    /// What the step brings about, all of it. Waited for.
    #[serde(default)]
    pub until: Vec<Condition>,
    /// Why nothing but the picture tells, for a step with no `until`.
    pub only_the_picture: Option<String>,
    /// Why the action must do nothing: what is in the tree stays as it was.
    pub nothing_happens: Option<String>,
    /// Seconds `until` may take.
    #[serde(default = "patience")]
    pub within: u32,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    /// The step is taken only in these looks (`narrow`, `palco`, `pt-BR`…).
    #[serde(default)]
    pub only_in: Vec<String>,
    #[serde(default)]
    pub not_in: Vec<String>,
}

fn patience() -> u32 {
    10
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Life {
    Open,
    /// The Bardo that started itself again, as after a restore.
    Again,
    /// As its close button does.
    Close,
    /// As a power cut does.
    Kill,
}

/// An element of the accessibility tree. It must be the only one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
    Name(String),
    Of(Element),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// The whole name, in en-US.
    pub name: Option<String>,
    /// The name's start.
    pub starts: Option<String>,
    /// A part of the name, where what it starts with moves (`8 more: …`).
    pub contains: Option<String>,
    /// The name in pt-BR, where the interface's own texts do not tell.
    pub pt: Option<String>,
    /// UI Automation's control type, in lower case (`button`, `edit`).
    pub role: Option<String>,
    /// The element it is in, by name: a card's group, a dialog.
    pub within: Option<Box<Target>>,
    /// What stands right under the panel it scrolls in: it is rolled clear
    /// of it before the action, for the tree also places what is hidden.
    pub above: Option<Box<Target>>,
    /// Which one, from 1 and in the tree's order, where no name tells.
    pub nth: Option<usize>,
    /// Where on it, from 0 to 1 across and down; its middle otherwise.
    pub at: Option<[f64; 2]>,
}

impl Target {
    pub fn element(&self) -> Element {
        match self {
            Target::Name(name) => Element {
                name: Some(name.clone()),
                ..Element::default()
            },
            Target::Of(element) => element.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drag {
    pub from: Target,
    pub to: Option<Target>,
    /// Pixels at 100%, in place of `to`.
    pub by: Option<[i32; 2]>,
    /// A key held all along: `alt`, `ctrl` or `shift`.
    pub holding: Option<String>,
    /// Seconds the pointer rests where it got to before it lets go: what a
    /// video has to show of a drag.
    pub rest: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wheel {
    pub over: Target,
    /// Down when negative.
    pub notches: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    pub field: Target,
    pub text: String,
}

/// Something a machine can read. Exactly one of the first thirteen.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub shows: Option<Target>,
    pub hides: Option<Target>,
    /// A tab, row, segment or box that is the chosen one.
    pub chosen: Option<Target>,
    /// A button that does nothing now. Windows reads it as enabled.
    pub off: Option<Target>,
    /// A button that works, after it was off while Bardo did something.
    pub on: Option<Target>,
    /// A field, with `is` or `holds`.
    pub field: Option<Target>,
    /// One value of Bardo's database, with `is` or `holds`.
    pub query: Option<String>,
    /// A file that is there: `{exports}/**/metadata.txt`; its text with
    /// `holds`.
    pub file: Option<String>,
    /// A file that is not there any more.
    pub no_file: Option<String>,
    /// A recording whose first request came, `times` in all.
    pub asked: Option<String>,
    /// Bardo closed itself, after a question answered.
    pub closed: Option<bool>,
    /// The window as Windows has it: `maximized`, `minimized`, `half` (of the
    /// screen), `moved` (since the step began) or its inner size, `640x600`;
    /// or `file`, Windows' file window open over it.
    pub window: Option<String>,
    /// What Windows opened for Bardo, in the browser or in Explorer: part of
    /// the window's title or of the address in it.
    pub opened: Option<String>,

    pub is: Option<String>,
    pub holds: Option<String>,
    pub times: Option<u32>,
}

/// What the step's picture is evidence of.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub check: String,
    /// What a machine can read of it: the harness's verdict.
    #[serde(default)]
    pub expect: Vec<Condition>,
    /// The seconds around the step, too.
    #[serde(default)]
    pub video: bool,
    /// The video starts this many steps before.
    #[serde(default)]
    pub since: usize,
    /// A picture of the whole screen: where the window is on it, a menu of
    /// Windows.
    #[serde(default)]
    pub screen: bool,
    /// Files a user could open, copied beside the picture.
    #[serde(default)]
    pub files: Vec<String>,
    /// About how it looks: also taken in pt-BR, at 90% and 125% and in the
    /// smallest window.
    #[serde(default)]
    pub look: bool,
}

/// The journeys of a folder, or of one file.
pub fn read_folder(folder: &Path) -> anyhow::Result<Vec<File>> {
    if folder.is_file() {
        return Ok(vec![read_file(folder)?]);
    }
    // The calibration set says what it plants beside its journeys.
    let plants = match folder.join(FILE).is_file() {
        true => Some(Plants::read(folder)?),
        false => None,
    };
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .with_context(|| format!("reading {}", folder.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    paths.retain(|path| {
        path.extension().is_some_and(|kind| kind == "toml") && !path.ends_with(FILE)
    });
    paths.sort();
    let always = folder.ends_with("e2e/qa/runner");
    let files = paths.iter().map(|path| {
        let plants = plants.clone();
        read_file(path).map(|file| File {
            plants,
            always,
            ..file
        })
    });
    files.collect()
}

fn read_file(path: &Path) -> anyhow::Result<File> {
    let text = std::fs::read_to_string(path)?;
    let mut file: File =
        toml::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    let name = path.file_stem().unwrap_or_default();
    file.name = name.to_string_lossy().into_owned();
    Ok(file)
}

/// What a step may be kept to or left out of.
pub const LOOKS: [&str; 12] = [
    "bancada", "palco", "caderno", "light", "dark", "terminal", "contrast", "narrow", "90", "125",
    "en-US", "pt-BR",
];

const ROLES: [&str; 28] = [
    "button",
    "checkbox",
    "combobox",
    "dataitem",
    "document",
    "edit",
    "group",
    "header",
    "hyperlink",
    "image",
    "list",
    "listitem",
    "menu",
    "menuitem",
    "pane",
    "progressbar",
    "radiobutton",
    "slider",
    "spinner",
    "splitbutton",
    "tab",
    "tabitem",
    "table",
    "text",
    "tooltip",
    "tree",
    "treeitem",
    "window",
];

/// What is wrong with `files`, in words; the guard test and `plan` ask.
pub fn problems(files: &[File]) -> Vec<String> {
    let mut found = Vec::new();
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for file in files {
        // A run's folder has the file's name.
        if !names.insert(&file.name) {
            found.push(format!("{}: another file has this name", file.name));
        }
        if file.minutes.is_some_and(|minutes| minutes > RUN_MINUTES) {
            found.push(format!(
                "{}: a run takes at most {RUN_MINUTES} minutes",
                file.name
            ));
        }
        if file.seed == Seed::FirstStart && !file.prepare.is_empty() {
            found.push(format!("{}: `prepare` would open Bardo first", file.name));
        }
        let recorded = |id: &str| {
            file.cassettes
                .iter()
                .any(|one| one.split(':').next() == Some(id))
        };
        if file.journey.is_empty() {
            found.push(format!("{}: no journey", file.name));
        }
        let looks = file.journey.iter().flat_map(|journey| &journey.step);
        let looks = looks.flat_map(|step| &step.evidence).any(|one| one.look);
        if file.seed == Seed::FirstStart && (file.every_look || looks) {
            found.push(format!(
                "{}: a first start has one look, its own",
                file.name
            ));
        }
        if file.first_look && file.every_look {
            found.push(format!(
                "{}: `first_look` is for a file with `every_look = false`",
                file.name
            ));
        }
        if let Some(plants) = &file.plants {
            found.extend(calibration_problems(file, plants));
        } else if file.look.is_some() {
            found.push(format!("{}: `look` is the calibration's", file.name));
        }
        for journey in &file.journey {
            let at = format!("{}, {}", file.name, journey.id);
            if !ids.insert(&journey.id) {
                found.push(format!("{at}: the id is taken"));
            }
            let plain = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
            if journey.id.is_empty() || !journey.id.chars().all(plain) {
                found.push(format!("{at}: an id is letters, digits, dots and dashes"));
            }
            let looks = journey.only_in.iter().chain(&journey.not_in);
            for look in looks.filter(|look| !LOOKS.contains(&look.as_str())) {
                found.push(format!("{at}: {look} is no look"));
            }
            for (n, step) in journey.step.iter().enumerate() {
                let at = format!("{at}, step {} ({})", n + 1, step.what);
                found.extend(
                    step.problems(n)
                        .into_iter()
                        .map(|one| format!("{at}: {one}")),
                );
                let kept = step.evidence.iter().flat_map(|one| &one.files);
                for path in kept.filter(|path| misplaced_stars(path)) {
                    found.push(format!("{at}: {path}: `**` stands for whole folders"));
                }
                for asked in step.conditions().filter_map(|one| one.asked.as_ref()) {
                    if !recorded(asked) {
                        found.push(format!("{at}: {asked} is not among the file's recordings"));
                    }
                }
            }
        }
    }
    found
}

/// Whether `path` has a `**` that is not a whole piece of it, or is its last:
/// the runner takes `*` for part of a name and `**` for every folder under one.
fn misplaced_stars(path: &str) -> bool {
    let (folders, file) = path.rsplit_once('/').unwrap_or(("", path));
    file.contains("**")
        || folders
            .split('/')
            .any(|piece| piece != "**" && piece.contains("**"))
}

/// A calibration run is one look, twice: right, and planted.
fn calibration_problems(file: &File, plants: &Plants) -> Vec<String> {
    let mut found = Vec::new();
    if file.look.is_none() {
        found.push(format!(
            "{}: a calibration file names its `look`",
            file.name
        ));
    }
    for journey in &file.journey {
        for evidence in journey.evidence() {
            let at = format!("{}, {}: {}", file.name, journey.id, evidence.check);
            if plants.of(&evidence.check).is_none() {
                found.push(format!("{at} is not in {FILE}"));
            }
            if evidence.look {
                found.push(format!("{at} is taken in one look"));
            }
        }
    }
    found
}

impl Journey {
    pub fn evidence(&self) -> impl Iterator<Item = &Evidence> {
        self.step.iter().flat_map(|step| &step.evidence)
    }

    /// Whether it acts on `wanted`, or waits for it to show.
    pub fn shows(&self, wanted: &Target) -> bool {
        self.step.iter().any(|step| {
            let hidden: Vec<_> = step
                .conditions()
                .filter_map(|one| one.hides.as_ref())
                .collect();
            step.targets().into_iter().any(|target| {
                !hidden.iter().any(|one| std::ptr::eq(*one, target))
                    && target.element() == wanted.element()
            })
        })
    }
}

impl Step {
    fn actions(&self) -> usize {
        [
            self.click.is_some(),
            self.double_click.is_some(),
            self.right_click.is_some(),
            self.shift_click.is_some(),
            self.hover.is_some(),
            self.drag.is_some(),
            self.wheel.is_some(),
            self.press.is_some(),
            self.text.is_some(),
            self.fill.is_some(),
            self.places.is_some(),
            self.choose_file.is_some(),
            self.bardo.is_some(),
            self.harness.is_some(),
            self.beside.is_some(),
            self.resize.is_some(),
        ]
        .iter()
        .filter(|one| **one)
        .count()
    }

    fn problems(&self, place: usize) -> Vec<String> {
        let mut found = Vec::new();
        let actions = self.actions();
        if actions > 1 {
            found.push("one action a step".to_owned());
        }
        // Opened, closed and finished are waited for by themselves.
        let waits = self.bardo.is_some() || self.harness.is_some();
        if self.nothing_happens.is_some()
            && (actions != 1
                || waits
                || !self.until.is_empty()
                || self.only_the_picture.is_some()
                || self.hover.is_some())
        {
            found
                .push("`nothing_happens` is about one action, and says the whole of it".to_owned());
        }
        match (self.until.is_empty(), &self.only_the_picture) {
            (true, None) if actions == 0 && self.evidence.is_empty() => {
                found.push("it does nothing".to_owned());
            }
            (true, None)
                if actions == 1
                    && !waits
                    && self.beside.is_none()
                    && self.nothing_happens.is_none() =>
            {
                found.push(
                    "say what it brings about (`until`), or why only the picture tells \
                 (`only_the_picture`)"
                        .to_owned(),
                )
            }
            (_, Some(_)) if waits => {
                found.push("nothing was on screen to compare a picture with".to_owned());
            }
            (false, Some(_)) => {
                found.push("`until` and `only_the_picture` contradict each other".to_owned());
            }
            _ => {}
        }
        if self.away.is_some() && self.click.is_none() && self.hover.is_none() {
            found.push("`away` goes with a `click` or a `hover`".to_owned());
        }
        if self.passes && (self.until.is_empty() || self.evidence.is_empty()) {
            found.push("`passes` goes with `until` and `evidence`".to_owned());
        }
        if self.again.is_some()
            && ((self.click.is_none() && self.press.is_none()) || self.only_the_picture.is_none())
        {
            found.push(
                "`again` goes with a `click` or a `press`, and with `only_the_picture`".to_owned(),
            );
        }
        if let Some(drag) = &self.drag
            && drag.to.is_some() == drag.by.is_some()
        {
            found.push("a drag goes `to` something or `by` pixels".to_owned());
        }
        if let Some(Drag {
            holding: Some(key), ..
        }) = &self.drag
            && !["alt", "ctrl", "shift"].contains(&key.as_str())
        {
            found.push(format!("a drag holds alt, ctrl or shift, not {key}"));
        }
        for condition in self.conditions() {
            found.extend(condition.problem());
        }
        for evidence in &self.evidence {
            let plain = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
            if evidence.check.is_empty() || !evidence.check.chars().all(plain) {
                found.push(format!("{:?} is no check's id", evidence.check));
            }
            if evidence.since > place {
                found.push(format!("no step {} before it", evidence.since));
            }
            if evidence.since > 0 && !evidence.video {
                found.push("`since` is about a video".to_owned());
            }
        }
        for look in self.only_in.iter().chain(&self.not_in) {
            if !LOOKS.contains(&look.as_str()) {
                found.push(format!("{look} is no look"));
            }
        }
        for target in self.targets() {
            found.extend(target.element().problem());
        }
        found
    }

    fn targets(&self) -> Vec<&Target> {
        let mut targets: Vec<&Target> = [
            &self.click,
            &self.double_click,
            &self.right_click,
            &self.shift_click,
            &self.hover,
        ]
        .into_iter()
        .flatten()
        .collect();
        targets.extend(
            self.drag
                .iter()
                .flat_map(|drag| drag.to.iter().chain([&drag.from])),
        );
        targets.extend(self.wheel.iter().map(|wheel| &wheel.over));
        targets.extend(self.fill.iter().map(|fill| &fill.field));
        targets.extend(self.conditions().filter_map(Condition::target));
        targets
    }

    pub fn conditions(&self) -> impl Iterator<Item = &Condition> {
        let expected = self.evidence.iter().flat_map(|one| &one.expect);
        self.until.iter().chain(expected)
    }

    pub fn targets_mut(&mut self) -> Vec<&mut Target> {
        let mut targets: Vec<&mut Target> = [
            &mut self.click,
            &mut self.double_click,
            &mut self.right_click,
            &mut self.shift_click,
            &mut self.hover,
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(drag) = &mut self.drag {
            targets.push(&mut drag.from);
            targets.extend(&mut drag.to);
        }
        targets.extend(self.wheel.iter_mut().map(|wheel| &mut wheel.over));
        targets.extend(self.fill.iter_mut().map(|fill| &mut fill.field));
        let conditions = self
            .until
            .iter_mut()
            .chain(self.evidence.iter_mut().flat_map(|one| &mut one.expect));
        targets.extend(conditions.filter_map(Condition::target_mut));
        targets
    }

    /// The database questions it asks, for the test that asks them.
    #[cfg(test)]
    pub fn queries(&self) -> impl Iterator<Item = &str> {
        self.conditions()
            .filter_map(|condition| condition.query.as_deref())
    }
}

impl Condition {
    fn target(&self) -> Option<&Target> {
        self.shows
            .as_ref()
            .or(self.hides.as_ref())
            .or(self.chosen.as_ref())
            .or(self.off.as_ref())
            .or(self.on.as_ref())
            .or(self.field.as_ref())
    }

    fn target_mut(&mut self) -> Option<&mut Target> {
        self.shows
            .as_mut()
            .or(self.hides.as_mut())
            .or(self.chosen.as_mut())
            .or(self.off.as_mut())
            .or(self.on.as_mut())
            .or(self.field.as_mut())
    }

    fn problem(&self) -> Option<String> {
        let kinds = [
            self.shows.is_some(),
            self.hides.is_some(),
            self.chosen.is_some(),
            self.off.is_some(),
            self.on.is_some(),
            self.field.is_some(),
            self.query.is_some(),
            self.file.is_some(),
            self.no_file.is_some(),
            self.asked.is_some(),
            self.closed == Some(true),
            self.window.is_some(),
            self.opened.is_some(),
        ];
        let read = self.is.is_some() || self.holds.is_some();
        let both = self.is.is_some() && self.holds.is_some();
        let has_value = self.field.is_some() || self.query.is_some();
        if kinds.iter().filter(|kind| **kind).count() != 1 {
            Some("a condition is about one thing".to_owned())
        } else if both || has_value != read && self.file.is_none() {
            Some("a field or a query needs `is` or `holds`, and nothing else takes them".to_owned())
        } else if self.file.is_some() && self.is.is_some() {
            Some("a file is read with `holds`".to_owned())
        } else if self.times.is_some() && self.asked.is_none() {
            Some("`times` is about a recording".to_owned())
        } else if let Some(path) = self.file.as_ref().or(self.no_file.as_ref())
            && misplaced_stars(path)
        {
            Some(format!("{path}: `**` stands for whole folders"))
        } else if let Some(window) = &self.window
            && !["maximized", "minimized", "half", "moved", "file"].contains(&window.as_str())
            && !window.split_once('x').is_some_and(|(width, height)| {
                width.parse::<u32>().is_ok() && height.parse::<u32>().is_ok()
            })
        {
            Some(format!("no window is {window}"))
        } else {
            None
        }
    }
}

impl Element {
    fn problem(&self) -> Option<String> {
        let names = [&self.name, &self.starts, &self.contains];
        let named = names.iter().filter(|name| name.is_some()).count();
        if named > 1 {
            return Some("one of `name`, `starts` and `contains`".to_owned());
        }
        if named == 0 && self.role.is_none() {
            return Some("a target needs a name or a role".to_owned());
        }
        if self.nth == Some(0) {
            return Some("`nth` counts from 1".to_owned());
        }
        if let Some(role) = &self.role
            && !ROLES.contains(&role.as_str())
        {
            return Some(format!("{role} is no role"));
        }
        [&self.within, &self.above]
            .into_iter()
            .flatten()
            .find_map(|other| other.element().problem())
    }
}
