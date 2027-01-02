//! 3D scenes (#735, docs/spec/3d-scenes.md, ADR-0067): scenes the user's
//! own Blender draws, for free. What a scene keeps of one: its make (a
//! relief map or a 3D model) and that make's typed data, the ground or the
//! file it is drawn from, the **plate** (the drawn frames, without a name on
//! them) and the clip that plays (the plate with the names Bardo wrote over
//! it). And what decides when either is out of date.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::composition::{CompositionValue, ValueField, check_shown_values, fingerprint_of};
use crate::custom_scene::{files_in, names_a_file};
use crate::{
    AspectRatio, ContentLanguage, Cue, Dossier, DossierEntryId, Graphics, Ground, GroundArea,
    MapColours, ReliefMap, SceneKind, SceneWords, Survey, ValueFlag, WritingMade, holds_digit,
};

mod labels;
mod model;
#[cfg(test)]
mod tests;
mod written;
#[cfg(test)]
mod written_tests;

pub use labels::{MODEL_PITCH, NameTrack, name_tracks};
pub use model::{
    HitGrid, ImportedModel, MODEL_LIMITS, ModelAction, ModelDeclaration, ModelError, ModelFacts,
    ModelFormat, ModelLabel, ModelLight, ModelLimits, ModelLook, ModelShot, NotModelHits,
};

pub use written::{MAX_CUES, SCRIPT_CONTRACT, WrittenScene};

/// The format 3D scenes are stored in.
pub const THREE_D_FORMAT: u64 = 1;
/// The frames a second a 3D scene is drawn at.
pub const THREE_D_FPS: u32 = 30;
/// What is drawn past the scene's end, so that a narration that moved a
/// little still fits.
const SPARE: Duration = Duration::from_millis(500);
/// How far a word may move before what waits for it is out of date.
const WORD_MOVES: Duration = Duration::from_millis(200);
/// How much of the end of a drawing may stay out of the cut: past this the
/// camera's move would be cut short.
const CUT_SHORT: Duration = Duration::from_secs(1);
/// The most characters of what a proposed map must show.
pub const MAX_MAP_SUBJECT: usize = 300;

/// What a 3D scene is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Make {
    #[default]
    Map,
    Model,
    /// A script a text model writes (#736).
    Written,
}

impl Make {
    pub const ALL: [Make; 3] = [Make::Map, Make::Model, Make::Written];
}

/// How a clip is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawFinish {
    Full,
    /// Half the width and height, a quarter of the samples.
    Quick,
}

impl DrawFinish {
    /// The size it is drawn at, for a render of `size`.
    pub fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        match self {
            DrawFinish::Full => (width, height),
            // Even, as every video's sides are.
            DrawFinish::Quick => (width / 4 * 2, height / 4 * 2),
        }
    }

    pub fn samples(self) -> u32 {
        match self {
            DrawFinish::Full => 32,
            DrawFinish::Quick => 8,
        }
    }
}

/// The frames a scene of `length` is drawn with.
pub fn drawn_frames(length: Duration) -> u32 {
    let whole = (length + SPARE).as_secs_f64() * f64::from(THREE_D_FPS);
    (whole.ceil() as u32).max(2)
}

/// What a scene wants its clip made with now.
#[derive(Debug, Clone, Copy)]
pub struct ThreeDWants<'a> {
    pub words: &'a SceneWords,
    pub graphics: &'a Graphics,
    pub aspect: AspectRatio,
    pub length: Duration,
}

/// What a plate was drawn from, in its own copy: the scene's may be edited
/// while the plate plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlateOf {
    Map {
        map: Box<ReliefMap>,
        ground: Ground,
    },
    Model {
        shot: Box<ModelShot>,
        facts: ModelFacts,
    },
    Written {
        script: String,
    },
}

/// The frames Blender drew, as a clip with no name on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plate {
    /// The file's name in the project folder.
    pub file: String,
    pub of: PlateOf,
    /// What it was drawn as ([`ThreeDScene::look`]), or what the user kept
    /// it for.
    look: String,
    /// When each word what it draws waits for was said, in milliseconds.
    times: Vec<Option<u64>>,
    /// The scene's length it was drawn or kept for.
    scene_ms: u64,
    pub frames: u32,
    pub size: (u32, u32),
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quick: bool,
    /// The Blender that drew it, by its version, and what it drew with, by
    /// the device's code.
    pub blender: String,
    pub device: String,
    pub samples: u32,
    /// What a frame took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_ms: Option<u64>,
    /// The job that drew it, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<WritingMade>,
}

impl Plate {
    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(f64::from(self.frames) / f64::from(THREE_D_FPS))
    }
}

/// What a drawing that ended made, for [`ThreeDScene::add_plate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnPlate {
    pub file: String,
    pub of: PlateOf,
    pub finish: DrawFinish,
    pub size: (u32, u32),
    pub frames: u32,
    pub blender: String,
    pub device: String,
    pub frame: Option<Duration>,
    pub made: Option<WritingMade>,
}

/// What a drawing was asked for: it is taken in only as that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlateAsk {
    look: String,
    times: Vec<Option<u64>>,
    scene_ms: u64,
}

impl PlateAsk {
    /// When each word what it draws waits for is said, in seconds: the four
    /// of [`ReliefMap::drawn_cues`], none for a 3D model. A written scene's
    /// are [`WrittenScene::cues`].
    pub fn seconds(&self) -> [Option<f64>; 4] {
        std::array::from_fn(|at| {
            let time = self.times.get(at).copied().flatten()?;
            Some(time as f64 / 1_000.0)
        })
    }

    pub fn frames(&self) -> u32 {
        drawn_frames(Duration::from_millis(self.scene_ms))
    }
}

/// The clip that plays: the plate with the names over it, or the plate's own
/// file when there is nothing to write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreeDClip {
    pub file: String,
    /// The plate it was made from.
    plate: String,
    /// What is written on it, and how.
    names: String,
    times: Vec<Option<u64>>,
    pub length_ms: u64,
}

impl ThreeDClip {
    pub fn length(&self) -> Duration {
        Duration::from_millis(self.length_ms)
    }

    /// A moment of it where everything has arrived: the frame that stands
    /// for it.
    pub fn settled_at(&self) -> Duration {
        self.length() * 4 / 5
    }
}

/// What the names were asked to be written as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamesAsk {
    plate: String,
    names: String,
    times: Vec<Option<u64>>,
}

/// Why a scene could not be drawn, for what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotDrawn {
    /// What it was asked as: another is tried afresh.
    look: String,
    pub why: NotDrawnWhy,
    /// What Blender or the sidecar said, in English.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotDrawnWhy {
    /// Blender draws its test map, but not this scene.
    Scene,
    /// Blender does not even draw its test map.
    Blender,
    /// The clip's file could not be written.
    Files,
}

/// Where a 3D scene stands. A drawing whose job runs reads as the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreeDState {
    /// A map with no ground, a 3D model with no file or not looked at yet,
    /// a written scene that says nothing of what it shows.
    ToSetUp,
    /// It says what it shows, and has no script.
    ToWrite,
    /// A writing ended before its verdict and no job runs it.
    Stopped {
        /// It has a script to stay with.
        has_script: bool,
    },
    /// A word it waits for is no longer the one it was set on.
    WordsChanged,
    /// It has all it needs, and no clip or one made from something else.
    ToDraw,
    /// Its frames are up to date and what is written over them is not:
    /// Bardo writes it by itself, in seconds and with no Blender.
    ToName,
    /// Its clip is up to date, and a newer script waits beside the one in
    /// use.
    Review,
    Ready {
        quick: bool,
    },
    /// Made by a newer Bardo: its clip plays, and nothing is edited.
    Newer,
}

impl ThreeDState {
    /// Whether the Scenes stage and the render wait for it.
    pub fn holds(self) -> bool {
        match self {
            Self::ToSetUp | Self::ToWrite | Self::WordsChanged | Self::ToDraw | Self::ToName => {
                true
            }
            Self::Stopped { has_script } => !has_script,
            Self::Review | Self::Ready { .. } | Self::Newer => false,
        }
    }
}

/// Everything a scene keeps of its 3D scene, every make's data included. Kept
/// while the scene is another kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreeDScene {
    format: u64,
    make: Make,
    /// The kind the scene was before, by its code.
    former: String,
    /// The planner proposed it and nobody touched it since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    proposed: bool,
    /// What the planner said the map must show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    map: Option<ReliefMap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ground: Option<Ground>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<ModelShot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    written: Option<WrittenScene>,
    /// The make it showed before *Written scene*, when it had something:
    /// what it goes back to when its first script does not come out right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before_written: Option<Make>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plate: Option<Plate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip: Option<ThreeDClip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    not_drawn: Option<NotDrawn>,
    /// A version's copy whose words moved: the user has yet to look.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unsettled: bool,
    /// Its names are in the language of the video it was copied from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    source_language: bool,
}

impl ThreeDScene {
    pub fn new(make: Make, former: SceneKind) -> Self {
        Self {
            format: THREE_D_FORMAT,
            make,
            former: former.code().to_owned(),
            proposed: false,
            subject: None,
            map: None,
            ground: None,
            model: None,
            written: None,
            before_written: None,
            plate: None,
            clip: None,
            not_drawn: None,
            unsettled: false,
            source_language: false,
        }
    }

    /// A map the planner proposed, with nothing fetched.
    pub fn proposed(map: ReliefMap, subject: &str) -> Self {
        let subject: String = subject.trim().chars().take(MAX_MAP_SUBJECT).collect();
        Self {
            proposed: true,
            subject: (!subject.is_empty()).then_some(subject),
            map: Some(map),
            ..Self::new(Make::Map, SceneKind::Drawn)
        }
    }

    pub fn make(&self) -> Make {
        self.make
    }

    /// Shows another make; what each holds stays.
    pub fn set_make(&mut self, make: Make) {
        if make == Make::Written && self.make != make {
            self.leaves_for_written();
        }
        self.proposed &= self.make == make;
        self.make = make;
    }

    pub fn map(&self) -> Option<&ReliefMap> {
        self.map.as_ref()
    }

    pub fn subject(&self) -> Option<&str> {
        self.subject.as_deref()
    }

    /// Takes the map as its form saved it, and makes it the scene's make.
    pub fn set_map(&mut self, map: ReliefMap) {
        self.set_make(Make::Map);
        if self.map.as_ref() != Some(&map) {
            let renamed = self.map.as_ref().map(|map| &map.names) != Some(&map.names);
            self.source_language &= !renamed;
            self.map = Some(map);
            self.proposed = false;
        }
        self.unsettled = false;
    }

    /// The ground that was fetched last, whether or not it is still that of
    /// the map.
    pub fn ground(&self) -> Option<&Ground> {
        self.ground.as_ref()
    }

    /// The ground the map is drawn from: `None` until it is fetched for the
    /// place and the width the map has now.
    pub fn ground_for_map(&self) -> Option<&Ground> {
        let area = GroundArea::of(self.map.as_ref()?);
        self.ground.as_ref().filter(|ground| ground.area == area)
    }

    pub fn set_ground(&mut self, ground: Ground) {
        self.ground = Some(ground);
        self.proposed = false;
    }

    pub fn model(&self) -> Option<&ModelShot> {
        self.model.as_ref()
    }

    /// Takes the 3D model as its form saved it, and makes it the scene's
    /// make.
    pub fn set_model(&mut self, model: ModelShot) {
        self.set_make(Make::Model);
        let renamed = self.model.as_ref().map(|model| &model.names) != Some(&model.names);
        self.source_language &= !renamed;
        self.model = Some(model);
        self.unsettled = false;
    }

    /// Takes in what Blender showed of the 3D model whose file is `digest`.
    /// Whether it still is the scene's.
    pub fn set_model_look(&mut self, digest: &str, look: ModelLook) -> bool {
        let Some(model) = self
            .model
            .as_mut()
            .filter(|model| model.file.digest == digest)
        else {
            return false;
        };
        model.look = Some(look);
        true
    }

    /// The kind to go back to.
    pub fn former(&self) -> SceneKind {
        SceneKind::from_code(&self.former)
            .filter(|kind| *kind != SceneKind::ThreeD)
            .unwrap_or_default()
    }

    pub(crate) fn came_from(&mut self, kind: SceneKind) {
        if kind != SceneKind::ThreeD {
            kind.code().clone_into(&mut self.former);
        }
    }

    /// Whether planning again loses nobody's work.
    pub fn is_only_proposed(&self) -> bool {
        self.proposed && self.plate.is_none()
    }

    pub fn plate(&self) -> Option<&Plate> {
        self.plate.as_ref()
    }

    /// The clip that plays in the cut.
    pub fn clip(&self) -> Option<&ThreeDClip> {
        self.clip.as_ref()
    }

    /// Whether its names are still in the language it was copied from.
    pub fn is_in_source_language(&self) -> bool {
        self.source_language
    }

    /// Why it was not drawn, as it is now.
    pub fn not_drawn(&self, wants: &ThreeDWants<'_>) -> Option<&NotDrawn> {
        let look = self.look(wants)?;
        self.not_drawn.as_ref().filter(|not| not.look == look)
    }

    /// The fingerprint of what Blender draws: everything but when its words
    /// are said and how long the scene is, which have a tolerance. No name,
    /// no version of Blender and no device is in it. `None` for a make with
    /// nothing in it.
    fn look(&self, wants: &ThreeDWants<'_>) -> Option<String> {
        let colours = &wants.graphics.colours;
        let own_colours = || {
            [
                colours.ground.to_string(),
                colours.accent.to_string(),
                colours.muted.to_string(),
                colours.ink.to_string(),
            ]
            .join(",")
        };
        let (what, coloured) = match self.make {
            Make::Map => {
                let map = self.map.as_ref()?;
                (map.drawn(), map.colours == MapColours::Channel)
            }
            Make::Model => {
                let model = self.model.as_ref()?;
                (model.drawn(), model.ground)
            }
            Make::Written => return self.written_look(wants),
        };
        Some(fingerprint_of(&[
            format!("{:?}", self.make),
            what,
            if coloured {
                own_colours()
            } else {
                String::new()
            },
            wants.aspect.code().to_owned(),
        ]))
    }

    /// The words what is drawn waits for.
    fn drawn_cues(&self) -> Vec<Option<&Cue>> {
        match (self.make, &self.map) {
            (Make::Map, Some(map)) => map.drawn_cues().to_vec(),
            _ => Vec::new(),
        }
    }

    /// When each word what is drawn waits for is said.
    fn drawn_times(&self, words: &SceneWords) -> Vec<Option<u64>> {
        match self.make {
            Make::Written => self.script_times(words),
            Make::Map | Make::Model => times(&self.drawn_cues(), words),
        }
    }

    /// The words what is written waits for.
    fn name_cues(&self) -> Vec<Option<&Cue>> {
        match self.make {
            Make::Written => Vec::new(),
            Make::Map => self.map.iter().flat_map(ReliefMap::written_cues).collect(),
            Make::Model => self
                .model
                .iter()
                .flat_map(|model| model.names.iter().map(|name| name.cue.as_ref()))
                .collect(),
        }
    }

    /// Whether every word it waits for is the one it was set on.
    fn holds_words(&self, words: &SceneWords) -> bool {
        if self.make == Make::Written {
            return self.script_holds(words);
        }
        !self.unsettled
            && self
                .drawn_cues()
                .into_iter()
                .chain(self.name_cues())
                .flatten()
                .all(|cue| cue.holds(words))
    }

    /// What it writes over its frames, as one text: names, where they
    /// point, and the look they are written in. Empty with nothing to write.
    fn names(&self, graphics: &Graphics) -> String {
        let names = match self.make {
            Make::Map => self.map.as_ref().map(ReliefMap::written),
            Make::Model => self.model.as_ref().map(ModelShot::written),
            Make::Written => None,
        }
        .unwrap_or_default();
        if names.is_empty() {
            return names;
        }
        fingerprint_of(&[names, format!("{graphics:?}")])
    }

    /// What a drawing is asked for now: `None` while it is not set up or its
    /// words changed.
    pub fn plate_ask(&self, wants: &ThreeDWants<'_>) -> Option<PlateAsk> {
        if !self.is_set_up() || !self.holds_words(wants.words) {
            return None;
        }
        self.ask(wants)
    }

    fn ask(&self, wants: &ThreeDWants<'_>) -> Option<PlateAsk> {
        Some(PlateAsk {
            look: self.look(wants)?,
            times: self.drawn_times(wants.words),
            scene_ms: millis(wants.length),
        })
    }

    /// What its names are to be written as, over the plate it has: `None`
    /// with no plate that is up to date.
    pub fn names_ask(&self, wants: &ThreeDWants<'_>) -> Option<NamesAsk> {
        if !self.holds_words(wants.words) || !self.plate_is_fresh(wants) {
            return None;
        }
        self.written_over(wants)
    }

    fn written_over(&self, wants: &ThreeDWants<'_>) -> Option<NamesAsk> {
        Some(NamesAsk {
            plate: self.plate.as_ref()?.file.clone(),
            names: self.names(wants.graphics),
            times: times(&self.name_cues(), wants.words),
        })
    }

    /// Whether anything is written over the frames.
    pub fn writes_names(&self) -> bool {
        match self.make {
            Make::Map => self
                .map
                .as_ref()
                .is_some_and(|map| !map.written().is_empty()),
            Make::Model => self
                .model
                .as_ref()
                .is_some_and(|model| !model.names.is_empty()),
            Make::Written => false,
        }
    }

    /// Whether it has all a drawing needs.
    pub fn is_set_up(&self) -> bool {
        match self.make {
            Make::Map => self.ground_for_map().is_some(),
            Make::Model => self
                .model
                .as_ref()
                .is_some_and(|model| model.look.is_some()),
            Make::Written => self.script().is_some(),
        }
    }

    fn plate_is_fresh(&self, wants: &ThreeDWants<'_>) -> bool {
        let (Some(plate), Some(ask)) = (&self.plate, self.ask(wants)) else {
            return false;
        };
        let drawn_for = Duration::from_millis(plate.scene_ms);
        plate.look == ask.look
            && are_near(&plate.times, &ask.times)
            && wants.length <= drawn_for + SPARE
            && wants.length + CUT_SHORT >= drawn_for
    }

    fn names_are_fresh(&self, wants: &ThreeDWants<'_>) -> bool {
        let (Some(clip), Some(ask)) = (&self.clip, self.written_over(wants)) else {
            return false;
        };
        clip.plate == ask.plate && clip.names == ask.names && are_near(&clip.times, &ask.times)
    }

    pub fn state(&self, wants: &ThreeDWants<'_>) -> ThreeDState {
        let fresh = self.plate_is_fresh(wants);
        if !fresh && !self.is_set_up() {
            return self.without_a_script().unwrap_or(ThreeDState::ToSetUp);
        }
        if !self.holds_words(wants.words) {
            return ThreeDState::WordsChanged;
        }
        if !fresh {
            return ThreeDState::ToDraw;
        }
        if !self.names_are_fresh(wants) {
            return ThreeDState::ToName;
        }
        if let Some(beside) = self.beside_the_script() {
            return beside;
        }
        ThreeDState::Ready {
            quick: self.plate.as_ref().is_some_and(|plate| plate.quick),
        }
    }

    /// Whether what plays is a *Quick version*, whatever waits beside it.
    pub fn plays_quick(&self, wants: &ThreeDWants<'_>) -> bool {
        let plays = matches!(
            self.state(wants),
            ThreeDState::Ready { .. }
                | ThreeDState::Review
                | ThreeDState::Stopped { has_script: true }
        );
        plays && self.plate.as_ref().is_some_and(|plate| plate.quick)
    }

    /// Takes in a drawing that was asked as `ask`: the scene may have
    /// changed meanwhile, and is *To draw* again then. The clip is what
    /// played until its names are written, unless there is none to write.
    pub fn add_plate(&mut self, ask: PlateAsk, drawn: DrawnPlate) {
        let plate = Plate {
            file: drawn.file,
            of: drawn.of,
            look: ask.look,
            times: ask.times,
            scene_ms: ask.scene_ms,
            frames: drawn.frames,
            size: drawn.size,
            quick: drawn.finish == DrawFinish::Quick,
            blender: drawn.blender,
            device: drawn.device,
            samples: drawn.finish.samples(),
            frame_ms: drawn.frame.map(millis),
            made: drawn.made,
        };
        // Whatever is to be written, the new frames play at once: the clip
        // of before shows another drawing.
        self.clip = Some(ThreeDClip {
            file: plate.file.clone(),
            plate: plate.file.clone(),
            names: String::new(),
            times: Vec::new(),
            length_ms: millis(plate.length()),
        });
        self.plate = Some(plate);
        self.not_drawn = None;
        self.proposed = false;
        self.drew_the_script();
    }

    /// Takes in the clip `file` whose names were asked as `ask`. `false`
    /// when the plate it was written over is no longer the scene's.
    pub fn add_names(&mut self, ask: NamesAsk, file: String) -> bool {
        let Some(plate) = self.plate.as_ref().filter(|plate| plate.file == ask.plate) else {
            return false;
        };
        self.clip = Some(ThreeDClip {
            file,
            plate: ask.plate,
            names: ask.names,
            times: ask.times,
            length_ms: millis(plate.length()),
        });
        true
    }

    /// With nothing to write, the clip is the plate itself. Whether that
    /// was so and something changed.
    pub fn plate_is_the_clip(&mut self, wants: &ThreeDWants<'_>) -> bool {
        if self.writes_names() || self.state(wants) != ThreeDState::ToName {
            return false;
        }
        self.names_ask(wants).is_some_and(|ask| {
            let file = ask.plate.clone();
            self.add_names(ask, file)
        })
    }

    pub fn failed(&mut self, ask: PlateAsk, why: NotDrawnWhy, detail: String) {
        self.not_drawn = Some(NotDrawn {
            look: ask.look,
            why,
            detail,
        });
    }

    /// *Keep this clip*: its frames are taken as they are for what the scene
    /// wants now, until something changes again; a word that changed is
    /// taken as the one now in its place. Returns whether it had a drawing
    /// to keep.
    pub fn keep_clip(&mut self, wants: &ThreeDWants<'_>) -> bool {
        if self.plate.is_none() {
            return false;
        }
        self.use_words_now(wants.words);
        let Some(ask) = self.ask(wants) else {
            return false;
        };
        let plate = self.plate.as_mut().expect("just looked");
        plate.look = ask.look;
        plate.times = ask.times;
        plate.scene_ms = ask.scene_ms;
        if let Some((clip, ask)) = self.written_over(wants).and_then(|ask| {
            let clip = self.clip.as_mut()?;
            Some((clip, ask))
        }) {
            // What is on it is kept too, when it was written over these
            // frames.
            if clip.plate == ask.plate {
                clip.names = ask.names;
                clip.times = ask.times;
            }
        }
        self.not_drawn = None;
        true
    }

    /// Each word it waits for is the one now in its place, the last for a
    /// place past the end; with no words it waits for none.
    pub fn use_words_now(&mut self, words: &SceneWords) {
        self.change_cues(|cue| Cue::on(words, cue.at.min(words.len().saturating_sub(1))));
        if let Some(written) = &mut self.written {
            written.use_words_now(words);
        }
        self.unsettled = false;
    }

    fn change_cues(&mut self, mut change: impl FnMut(&Cue) -> Option<Cue>) {
        if let Some(map) = &mut self.map {
            map.change_cues(&mut change);
        }
        for name in self.model.iter_mut().flat_map(|model| &mut model.names) {
            name.cue = name.cue.as_ref().and_then(&mut change);
        }
    }

    /// Its cues moved to the words at the same place of a version's
    /// narration ([`Cue::moved`]). The user looks at them before it draws
    /// when any fell on another word.
    pub fn moved(mut self, from: usize, to: &SceneWords) -> Self {
        let mut other = false;
        self.change_cues(|cue| {
            let moved = cue.moved(from, to);
            other |= moved.as_ref().map(|cue| &cue.word) != Some(&cue.word);
            moved
        });
        self.unsettled |= other;
        self.written = self.written.map(|written| written.moved(from, to));
        self
    }

    /// What a version of the video takes with it (ADR-0023): everything but
    /// a failure. In another language its names are marked, and what is
    /// drawn plays on while it still fits.
    pub fn for_a_version(
        mut self,
        entries: &HashMap<DossierEntryId, DossierEntryId>,
        other_language: bool,
    ) -> Self {
        self.not_drawn = None;
        self.source_language |= other_language && self.has_names();
        self.written = self.written.map(WrittenScene::for_a_version);
        self.with_entries(entries)
    }

    fn has_names(&self) -> bool {
        self.map.as_ref().is_some_and(|map| !map.names.is_empty())
            || self
                .model
                .as_ref()
                .is_some_and(|model| !model.names.is_empty())
    }

    /// Its names' entries renamed by `entries`; one not copied names none.
    pub fn with_entries(mut self, entries: &HashMap<DossierEntryId, DossierEntryId>) -> Self {
        let renamed = |entry: &mut Option<DossierEntryId>| {
            *entry = entry.and_then(|id| entries.get(&id).copied())
        };
        if let Some(map) = &mut self.map {
            map.names
                .iter_mut()
                .for_each(|name| renamed(&mut name.entry));
            map.water
                .iter_mut()
                .for_each(|water| renamed(&mut water.entry));
        }
        for name in self.model.iter_mut().flat_map(|model| &mut model.names) {
            renamed(&mut name.entry);
        }
        self
    }

    /// The value check (docs/spec/composed-scenes.md § *The dossier tie*) of
    /// what it writes: each flagged name by its place, `None` for the metres
    /// of a rise.
    pub fn check_values(
        &self,
        dossier: &Dossier,
        language: ContentLanguage,
    ) -> Vec<(Option<usize>, ValueFlag)> {
        let (places, flagged) = match self.make {
            Make::Map => {
                let Some(map) = &self.map else {
                    return Vec::new();
                };
                let rise = map.water.as_ref().map(|water| water.text());
                let values = map.values(rise.as_deref().unwrap_or_default());
                (
                    map.value_names(),
                    check_shown_values(values, dossier, language),
                )
            }
            Make::Model => {
                let names = self.model.iter().flat_map(|model| &model.names).enumerate();
                let (places, values) = names
                    .filter(|(_, name)| holds_digit(&name.text))
                    .map(|(at, name)| {
                        let value = CompositionValue {
                            field: ValueField::Text(&name.text),
                            entry: name.entry,
                        };
                        (Some(at), value)
                    })
                    .unzip();
                (places, check_shown_values(values, dossier, language))
            }
            // It writes none: a text in it refuses the script.
            Make::Written => return Vec::new(),
        };
        flagged
            .into_iter()
            .map(|flagged| (places[flagged.value], flagged.flag))
            .collect()
    }

    /// Every file it holds in the project folder, each once.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let mut files: BTreeSet<&str> = BTreeSet::new();
        files.extend(self.ground.iter().map(|ground| ground.file.as_str()));
        files.extend(self.model.iter().flat_map(ModelShot::files));
        files.extend(self.written.iter().flat_map(WrittenScene::files));
        files.extend(self.clip.iter().map(|clip| clip.file.as_str()));
        if let Some(plate) = &self.plate {
            files.insert(&plate.file);
            match &plate.of {
                PlateOf::Map { ground, .. } => files.insert(&ground.file),
                // Its file is only needed to draw.
                PlateOf::Model { .. } => false,
                PlateOf::Written { .. } => false,
            };
        }
        files.into_iter()
    }

    /// The make its clip shows, which may not be the one it is now.
    pub fn shown_make(&self) -> Option<Make> {
        self.plate.as_ref().map(|plate| match plate.of {
            PlateOf::Map { .. } => Make::Map,
            PlateOf::Model { .. } => Make::Model,
            PlateOf::Written { .. } => Make::Written,
        })
    }

    /// Whose work the clip `file` shows, when it is this scene's: what its
    /// video credits.
    pub fn credits_of(&self, file: &str) -> Option<ThreeDCredit<'_>> {
        let is_shown = self.clip.as_ref().is_some_and(|clip| clip.file == file)
            || self.plate.as_ref().is_some_and(|plate| plate.file == file);
        if !is_shown {
            return None;
        }
        match &self.plate.as_ref()?.of {
            PlateOf::Map { ground, .. } => Some(ThreeDCredit::Surveys(ground.surveys())),
            PlateOf::Model { shot, .. } => Some(ThreeDCredit::Model(&shot.file.declaration)),
            PlateOf::Written { .. } => None,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a 3D scene serializes")
    }

    /// Whether everything in it is within its limits: a record that came in
    /// a package is read like any other text from outside.
    fn is_sound(&self) -> bool {
        self.format <= THREE_D_FORMAT
            && self.files().all(names_a_file)
            && self.map.iter().all(|map| map.check().is_ok())
            && self.model.iter().all(|model| model.check().is_ok())
            && self.written.iter().all(WrittenScene::is_sound)
            && self.before_written != Some(Make::Written)
            && self.plate.iter().all(|plate| {
                (2..=60 * 60 * THREE_D_FPS).contains(&plate.frames)
                    && plate.size.0.min(plate.size.1) >= 16
                    && plate.size.0.max(plate.size.1) <= 8_192
                    && match &plate.of {
                        PlateOf::Map { map, .. } => map.check().is_ok(),
                        PlateOf::Model { shot, facts } => shot.check().is_ok() && facts.is_sound(),
                        PlateOf::Written { .. } => true,
                    }
            })
    }
}

/// Whose work a 3D scene shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreeDCredit<'a> {
    Surveys(Vec<Survey>),
    Model(&'a ModelDeclaration),
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn times(cues: &[Option<&Cue>], words: &SceneWords) -> Vec<Option<u64>> {
    cues.iter()
        .map(|cue| cue.and_then(|cue| cue.time(words)).map(millis))
        .collect()
}

/// Whether each word is said when it was, or close enough.
fn are_near(then: &[Option<u64>], now: &[Option<u64>]) -> bool {
    then.len() == now.len()
        && then.iter().zip(now).all(|two| match two {
            (Some(then), Some(now)) => then.abs_diff(*now) <= millis(WORD_MOVES),
            (then, now) => then == now,
        })
}

/// A 3D scene as the scene stores it, whether or not this Bardo reads it.
/// What it cannot read is kept to the byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredThreeDScene {
    Readable(Box<ThreeDScene>),
    /// Of a newer format or another make (*Made by a newer Bardo*), or not
    /// readable: its clip plays, and there is nothing to edit.
    Newer {
        text: String,
        clip: Option<ThreeDClip>,
        files: Vec<String>,
    },
}

impl StoredThreeDScene {
    /// Reads `text` as it was stored. Nothing is rewritten, whatever it
    /// holds.
    pub fn read(text: String) -> Self {
        if let Ok(scene) = serde_json::from_str::<ThreeDScene>(&text)
            && scene.is_sound()
        {
            return Self::Readable(Box::new(scene));
        }
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let clip = value
            .get("clip")
            .and_then(|clip| serde_json::from_value::<ThreeDClip>(clip.clone()).ok())
            .filter(|clip| names_a_file(&clip.file));
        let mut files = Vec::new();
        files_in(&value, &mut files);
        Self::Newer { text, clip, files }
    }

    pub fn of(scene: ThreeDScene) -> Self {
        Self::Readable(Box::new(scene))
    }

    pub fn text(&self) -> String {
        match self {
            Self::Readable(scene) => scene.to_json(),
            Self::Newer { text, .. } => text.clone(),
        }
    }

    pub fn scene(&self) -> Option<&ThreeDScene> {
        match self {
            Self::Readable(scene) => Some(scene),
            Self::Newer { .. } => None,
        }
    }

    pub fn scene_mut(&mut self) -> Option<&mut ThreeDScene> {
        match self {
            Self::Readable(scene) => Some(scene),
            Self::Newer { .. } => None,
        }
    }

    /// The clip that plays in the cut.
    pub fn clip(&self) -> Option<&ThreeDClip> {
        match self {
            Self::Readable(scene) => scene.clip(),
            Self::Newer { clip, .. } => clip.as_ref(),
        }
    }

    pub fn files(&self) -> Box<dyn Iterator<Item = &str> + '_> {
        match self {
            Self::Readable(scene) => Box::new(scene.files()),
            Self::Newer { files, .. } => Box::new(files.iter().map(String::as_str)),
        }
    }

    /// As it comes out of a package or a backup
    /// ([`ThreeDScene::from_outside`]). In one this Bardo cannot read, which
    /// a later one may, whatever looks like a script is marked as well, and no
    /// writing goes on.
    pub fn from_outside(self) -> Self {
        fn mark(value: &mut Value) -> bool {
            let mut marked = false;
            match value {
                Value::Object(fields) => {
                    if fields.contains_key("page") && fields.contains_key("contract") {
                        fields.insert("from_outside".to_owned(), Value::Bool(true));
                        marked = true;
                    }
                    // Going on with it would run what it holds.
                    if fields.get("writing").is_some_and(Value::is_object) {
                        fields.remove("writing");
                        marked = true;
                    }
                    for field in fields.values_mut() {
                        marked |= mark(field);
                    }
                }
                Value::Array(items) => {
                    for item in items {
                        marked |= mark(item);
                    }
                }
                _ => {}
            }
            marked
        }
        match self {
            Self::Readable(scene) => Self::of(scene.from_outside()),
            Self::Newer { text, clip, files } => {
                let marked = (serde_json::from_str::<Value>(&text).ok())
                    .and_then(|mut value| mark(&mut value).then(|| value.to_string()));
                Self::Newer {
                    text: marked.unwrap_or(text),
                    clip,
                    files,
                }
            }
        }
    }

    /// The scene changed by `change`; one this Bardo cannot read is copied
    /// untouched.
    pub fn map(self, change: impl FnOnce(ThreeDScene) -> ThreeDScene) -> Self {
        match self {
            Self::Readable(scene) => Self::of(change(*scene)),
            newer => newer,
        }
    }
}
