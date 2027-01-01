//! The 3D model a user brings: its file, on what basis they use it, and how
//! it is shown.

use serde::{Deserialize, Serialize};

use crate::{
    Basis, BasisKind, Cue, DeclarationDraft, DeclarationError, DossierEntryId, MAX_CUE_WORD,
    check_declaration, composition_text,
};

/// The most a 3D model may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelLimits {
    pub names: usize,
    pub name: usize,
    /// Of its file.
    pub bytes: u64,
    /// Past this many, Bardo warns.
    pub triangles: u64,
    /// Its real size, in millimetres: outside, its unit is likely another.
    pub usual_mm: (u64, u64),
}

pub const MODEL_LIMITS: ModelLimits = ModelLimits {
    names: 4,
    name: 40,
    bytes: 200 * 1024 * 1024,
    triangles: 5_000_000,
    usual_mm: (10, 100_000),
};

/// Why typed data is not a 3D model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    #[error("the start angle is not within a turn")]
    Angle,
    #[error("there are more than 4 names")]
    TooManyNames,
    /// Name `0` is empty, too long or has a sign that cannot be drawn.
    #[error("name {0} cannot be written")]
    Name(usize),
    /// Name `0` points outside the model.
    #[error("name {0} is not on the 3D model")]
    NameOutside(usize),
    #[error("a word is too long")]
    Word,
    #[error("what Blender said of it is not possible")]
    Facts,
}

/// The formats a 3D model may come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFormat {
    Glb,
    Usdz,
}

impl ModelFormat {
    pub const ALL: [ModelFormat; 2] = [ModelFormat::Glb, ModelFormat::Usdz];

    pub fn extension(self) -> &'static str {
        match self {
            ModelFormat::Glb => "glb",
            ModelFormat::Usdz => "usdz",
        }
    }
}

/// The declaration a 3D model came with (ADR-0056), kept beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelDeclaration {
    /// The kind of basis, by its code.
    basis: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub credit_line: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notice: String,
    /// When the user confirmed it, in seconds since 1970.
    pub declared_at: u64,
}

impl ModelDeclaration {
    /// The declaration `draft` makes, under the rules of every declared
    /// import. A 3D model is no work that is commented on in excerpts.
    pub fn new(draft: &DeclarationDraft, at: u64) -> Result<Self, DeclarationError> {
        let (basis, credit_line, notice) = check_declaration(draft)?;
        Ok(Self {
            basis: basis.kind().code().to_owned(),
            detail: basis.detail().to_owned(),
            credit_line,
            notice,
            declared_at: at,
        })
    }

    /// A basis of a newer Bardo reads as *something else*, never as the
    /// user's own.
    pub fn basis(&self) -> Basis {
        let kind = BasisKind::from_code(&self.basis).unwrap_or(BasisKind::Other);
        Basis::of(kind, &self.detail)
    }
}

/// The file of a 3D model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportedModel {
    /// Its name in the project folder.
    pub file: String,
    /// The name it came with.
    pub name: String,
    pub format: ModelFormat,
    /// SHA-256 of its bytes.
    pub digest: String,
    pub declaration: ModelDeclaration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAction {
    #[default]
    Turn,
    Approach,
}

impl ModelAction {
    pub const ALL: [ModelAction; 2] = [ModelAction::Turn, ModelAction::Approach];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelLight {
    #[default]
    Studio,
    Side,
    Dark,
    Daylight,
}

impl ModelLight {
    pub const ALL: [ModelLight; 4] = [
        ModelLight::Studio,
        ModelLight::Side,
        ModelLight::Dark,
        ModelLight::Daylight,
    ];

    /// Stable name, as the script reads it.
    pub fn code(self) -> &'static str {
        match self {
            ModelLight::Studio => "studio",
            ModelLight::Side => "side",
            ModelLight::Dark => "dark",
            ModelLight::Daylight => "daylight",
        }
    }
}

/// A name written over a 3D model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelLabel {
    pub text: String,
    /// Where it points, in thousandths of the model's half size, before it
    /// is turned.
    pub at: [i16; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<Cue>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::relief::entry_id"
    )]
    pub entry: Option<DossierEntryId>,
}

/// What Blender found in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelFacts {
    pub triangles: u64,
    /// Its real size, in millimetres: across, deep and high.
    pub size_mm: [u64; 3],
    /// How far the camera stands for the frame it was drawn in, in
    /// thousandths of the model's half size.
    pub distance: u32,
}

impl ModelFacts {
    pub(super) fn is_sound(&self) -> bool {
        (1_000..=1_000_000).contains(&self.distance)
    }

    pub fn is_heavy(&self) -> bool {
        self.triangles > MODEL_LIMITS.triangles
    }

    /// Its longest side is under 1 cm or over 100 m: mostly another unit.
    pub fn has_an_odd_size(&self) -> bool {
        let longest = self.size_mm.into_iter().max().unwrap_or(0);
        !(MODEL_LIMITS.usual_mm.0..=MODEL_LIMITS.usual_mm.1).contains(&longest)
    }
}

/// How a 3D model looks: one frame Blender drew, where each place of it is,
/// and what was found in the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelLook {
    /// The picture, in the project folder.
    pub file: String,
    /// The file of its [`HitGrid`].
    pub hits: String,
    /// What it was drawn as: [`ModelShot::looks`].
    pub of: String,
    pub facts: ModelFacts,
}

/// A 3D model, as its form makes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelShot {
    pub file: ImportedModel,
    #[serde(default)]
    pub action: ModelAction,
    /// The angle it starts at, in degrees.
    #[serde(default)]
    pub angle: u16,
    #[serde(default)]
    pub light: ModelLight,
    /// Whether it stands on a ground in the channel's colours.
    #[serde(default)]
    pub ground: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<ModelLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<ModelLook>,
}

/// How fast a 3D model turns, in degrees a second, and the most it does.
const TURN: f64 = 40.0;
const FULL_TURN: f64 = 360.0;

impl ModelShot {
    pub fn new(file: ImportedModel) -> Self {
        Self {
            file,
            action: ModelAction::default(),
            angle: 30,
            light: ModelLight::default(),
            ground: true,
            names: Vec::new(),
            look: None,
        }
    }

    /// The first rule it breaks.
    pub fn check(&self) -> Result<(), ModelError> {
        if self.angle >= 360 {
            return Err(ModelError::Angle);
        }
        if self.names.len() > MODEL_LIMITS.names {
            return Err(ModelError::TooManyNames);
        }
        for (index, name) in self.names.iter().enumerate() {
            if composition_text(&name.text, MODEL_LIMITS.name).as_deref() != Ok(name.text.as_str())
            {
                return Err(ModelError::Name(index));
            }
            if name.at.iter().any(|at| !(-1_000..=1_000).contains(at)) {
                return Err(ModelError::NameOutside(index));
            }
            if name
                .cue
                .as_ref()
                .is_some_and(|cue| cue.word.chars().count() > MAX_CUE_WORD)
            {
                return Err(ModelError::Word);
            }
        }
        match &self.look {
            Some(look) if !look.facts.is_sound() => Err(ModelError::Facts),
            _ => Ok(()),
        }
    }

    /// Everything its picture depends on, but the shape of the frame and the
    /// channel's colours.
    pub fn looks(&self) -> String {
        format!(
            "{};{};{:?};{}",
            self.file.digest, self.angle, self.light, self.ground
        )
    }

    /// Everything its clip depends on, but those and its length.
    pub(super) fn drawn(&self) -> String {
        format!("{};{:?}", self.looks(), self.action)
    }

    /// Its names and where they point, as one text; empty with none.
    pub(super) fn written(&self) -> String {
        let names = self.names.iter().map(|name| {
            let [x, y, z] = name.at;
            format!("{x},{y},{z}:{}", name.text)
        });
        names.collect::<Vec<_>>().join("\n")
    }

    pub(super) fn files(&self) -> impl Iterator<Item = &str> {
        let look = self
            .look
            .iter()
            .flat_map(|look| [look.file.as_str(), look.hits.as_str()]);
        std::iter::once(self.file.file.as_str()).chain(look)
    }

    /// For each frame, the angle it is turned to, in degrees, and how far
    /// the camera stands, as a share of where the whole of it fits.
    pub fn moves(&self, frames: u32) -> Vec<(f64, f64)> {
        let start = f64::from(self.angle);
        let last = f64::from(frames.saturating_sub(1).max(1));
        (0..frames)
            .map(|frame| {
                let share = f64::from(frame) / last;
                match self.action {
                    ModelAction::Turn => {
                        let whole = (last / f64::from(super::THREE_D_FPS) * TURN).min(FULL_TURN);
                        (start + whole * share, 1.0)
                    }
                    ModelAction::Approach => {
                        let eased = share * share * (3.0 - 2.0 * share);
                        (start + 14.0 * share, 1.6 - 0.75 * eased)
                    }
                }
            })
            .collect()
    }
}

/// Where each place of a 3D model's picture is on the model: what a click on
/// the picture points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HitGrid {
    columns: usize,
    rows: usize,
    /// Row by row from the top left; `None` past the model.
    hits: Vec<Option<[i16; 3]>>,
}

/// A stored file that is no grid of places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a grid of places")]
pub struct NotModelHits;

impl HitGrid {
    pub fn new(columns: usize, rows: usize, hits: Vec<Option<[i16; 3]>>) -> Option<Self> {
        let whole = (1..=256).contains(&columns)
            && (1..=256).contains(&rows)
            && hits.len() == columns * rows
            && hits
                .iter()
                .flatten()
                .flatten()
                .all(|at| (-1_000..=1_000).contains(at));
        whole.then_some(Self {
            columns,
            rows,
            hits,
        })
    }

    /// What is at a place of the picture, from its left and its top edge as
    /// shares of its sides; the nearest place of the model close by.
    pub fn at(&self, x: f64, y: f64) -> Option<[i16; 3]> {
        let place = |share: f64, count: usize| {
            ((share.clamp(0.0, 1.0) * count as f64) as usize).min(count - 1) as i64
        };
        let (column, row) = (place(x, self.columns), place(y, self.rows));
        let mut near: Vec<(i64, i64)> = (-2..=2)
            .flat_map(|down| (-2..=2).map(move |across| (across, down)))
            .collect();
        near.sort_by_key(|(across, down)| across * across + down * down);
        near.into_iter().find_map(|(across, down)| {
            let column = usize::try_from(column + across)
                .ok()
                .filter(|column| *column < self.columns)?;
            let row = usize::try_from(row + down).ok()?;
            *self.hits.get(row * self.columns + column)?
        })
    }

    /// Where the picture shows the place `at`, as shares of its sides;
    /// `None` for one it does not show.
    pub fn place_of(&self, at: [i16; 3]) -> Option<(f64, f64)> {
        /// How far from a place of the picture it may be, in thousandths.
        const CLOSE: i64 = 60;
        let far = |hit: &[i16; 3]| -> i64 {
            (hit.iter().zip(at))
                .map(|(a, b)| (i64::from(*a) - i64::from(b)).pow(2))
                .sum()
        };
        let (place, hit) = (self.hits.iter().enumerate())
            .filter_map(|(place, hit)| Some((place, hit.as_ref()?)))
            .min_by_key(|(_, hit)| far(hit))?;
        let share = |at: usize, of: usize| (at as f64 + 0.5) / of as f64;
        (far(hit) <= CLOSE * CLOSE).then(|| {
            (
                share(place % self.columns, self.columns),
                share(place / self.columns, self.rows),
            )
        })
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a grid serializes")
    }

    pub fn read(text: &str) -> Result<Self, NotModelHits> {
        let read: Self = serde_json::from_str(text).map_err(|_| NotModelHits)?;
        Self::new(read.columns, read.rows, read.hits).ok_or(NotModelHits)
    }
}
