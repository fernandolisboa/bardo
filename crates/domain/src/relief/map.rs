//! The typed data of a relief map: closed, and refused whole when a key or
//! a value is not one of these.

use serde::{Deserialize, Serialize};

use super::GeoPoint;
use crate::composition::{CompositionValue, ValueField};
use crate::{Cue, DossierEntryId, MAX_CUE_WORD, SceneWords, composition_text, holds_digit};

/// The most a map may hold, and how far its numbers go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapLimits {
    pub names: usize,
    pub name: usize,
    /// Degrees from the equator the centre may lie at.
    pub latitude: u8,
    pub width_km: (u32, u32),
    pub height: (u8, u8),
    pub route: (usize, usize),
    pub rise: (u16, u16),
}

pub const MAP_LIMITS: MapLimits = MapLimits {
    names: 6,
    name: 40,
    latitude: 80,
    width_km: (5, 1_500),
    height: (1, 10),
    route: (2, 12),
    rise: (1, 1_000),
};

/// Why typed data is not a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MapError {
    #[error("the centre is more than 80 degrees from the equator")]
    Centre,
    #[error("the width is not between 5 and 1,500 km")]
    Width,
    #[error("the height is not between 1 and 10 times the real one")]
    Height,
    #[error("there are more than 6 names")]
    TooManyNames,
    /// Name `0` is empty, too long or has a sign that cannot be drawn.
    #[error("name {0} cannot be written")]
    Name(usize),
    /// Name `0` lies outside the map.
    #[error("name {0} is outside the map")]
    NameOutside(usize),
    #[error("a route has 2 to 12 points")]
    RouteLength,
    /// Point `0` of the route lies outside the map.
    #[error("point {0} of the route is outside the map")]
    RouteOutside(usize),
    #[error("the camera follows a route, and there is none")]
    NoRoute,
    #[error("the water rises between 1 and 1,000 metres")]
    Rise,
    #[error("a word is too long")]
    Word,
}

/// What a map is drawn around.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapCentre {
    /// The name it was picked by; `None` for coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub at: GeoPoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapColours {
    /// Rock, green, snow and sea.
    #[default]
    Natural,
    /// A ramp of the channel's graphics.
    Channel,
}

impl MapColours {
    pub const ALL: [MapColours; 2] = [MapColours::Natural, MapColours::Channel];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapCamera {
    #[default]
    FlyIn,
    Orbit,
    FollowRoute,
    /// Looks down, then across the land.
    Across,
}

impl MapCamera {
    pub const ALL: [MapCamera; 4] = [
        MapCamera::FlyIn,
        MapCamera::Orbit,
        MapCamera::FollowRoute,
        MapCamera::Across,
    ];
}

/// A name written over the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapName {
    pub text: String,
    pub at: GeoPoint,
    /// The word it enters on; there from the start without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<Cue>,
    /// The dossier's entry its digits come from.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "entry_id")]
    pub entry: Option<DossierEntryId>,
}

/// A line drawn from one point to the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapRoute {
    pub points: Vec<GeoPoint>,
    /// The word it starts on, and the one it arrives on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Cue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Cue>,
}

/// Water that rises above today's sea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapRise {
    pub metres: u16,
    /// Whether the metres are written on the picture.
    #[serde(default)]
    pub shown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Cue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Cue>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "entry_id")]
    pub entry: Option<DossierEntryId>,
}

impl MapRise {
    /// As it is written on the picture.
    pub fn text(&self) -> String {
        format!("+{} m", self.metres)
    }
}

/// A relief map, as its form makes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReliefMap {
    pub centre: MapCentre,
    /// The ground across the longest side of the frame.
    pub width_km: u32,
    /// How many times the real height is drawn.
    pub height: u8,
    #[serde(default)]
    pub colours: MapColours,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<MapName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<MapRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water: Option<MapRise>,
    #[serde(default)]
    pub camera: MapCamera,
}

impl ReliefMap {
    /// The map of `centre`, with what starts out best for its width.
    pub fn around(centre: MapCentre, width_km: u32) -> Self {
        let width_km = width_km.clamp(MAP_LIMITS.width_km.0, MAP_LIMITS.width_km.1);
        Self {
            centre,
            width_km,
            height: Self::starting_height(width_km),
            colours: MapColours::default(),
            names: Vec::new(),
            route: None,
            water: None,
            camera: MapCamera::default(),
        }
    }

    /// The wider the map, the flatter its real relief looks.
    pub fn starting_height(width_km: u32) -> u8 {
        match width_km {
            ..=25 => 1,
            26..=80 => 2,
            81..=200 => 3,
            201..=450 => 5,
            451..=800 => 7,
            _ => 10,
        }
    }

    /// The first rule it breaks.
    pub fn check(&self) -> Result<(), MapError> {
        let limits = MAP_LIMITS;
        let at = self.centre.at;
        if at.latitude().abs() > f64::from(limits.latitude) || at.longitude().abs() > 180.0 {
            return Err(MapError::Centre);
        }
        if !(limits.width_km.0..=limits.width_km.1).contains(&self.width_km) {
            return Err(MapError::Width);
        }
        if !(limits.height.0..=limits.height.1).contains(&self.height) {
            return Err(MapError::Height);
        }
        if self.names.len() > limits.names {
            return Err(MapError::TooManyNames);
        }
        for (index, name) in self.names.iter().enumerate() {
            if composition_text(&name.text, limits.name).as_deref() != Ok(name.text.as_str()) {
                return Err(MapError::Name(index));
            }
            if !self.holds(name.at) {
                return Err(MapError::NameOutside(index));
            }
        }
        if let Some(route) = &self.route {
            if !(limits.route.0..=limits.route.1).contains(&route.points.len()) {
                return Err(MapError::RouteLength);
            }
            if let Some(index) = route.points.iter().position(|point| !self.holds(*point)) {
                return Err(MapError::RouteOutside(index));
            }
        } else if self.camera == MapCamera::FollowRoute {
            return Err(MapError::NoRoute);
        }
        if let Some(water) = &self.water
            && !(limits.rise.0..=limits.rise.1).contains(&water.metres)
        {
            return Err(MapError::Rise);
        }
        if self
            .cues()
            .any(|cue| cue.word.chars().count() > MAX_CUE_WORD)
        {
            return Err(MapError::Word);
        }
        Ok(())
    }

    /// Whether `point` lies on the map: in the square its width makes
    /// around the centre.
    pub fn holds(&self, point: GeoPoint) -> bool {
        let half = f64::from(self.width_km) / 2.0;
        let (east, north) = self.centre.at.to(point);
        point.is_on_earth() && east.abs() <= half && north.abs() <= half
    }

    /// Every word something of it waits for.
    pub fn cues(&self) -> impl Iterator<Item = &Cue> {
        self.names
            .iter()
            .filter_map(|name| name.cue.as_ref())
            .chain(self.drawn_cues().into_iter().flatten())
    }

    /// The words what Blender draws waits for: the route's two, then the
    /// water's.
    pub fn drawn_cues(&self) -> [Option<&Cue>; 4] {
        let route = self.route.as_ref();
        let water = self.water.as_ref();
        [
            route.and_then(|route| route.from.as_ref()),
            route.and_then(|route| route.to.as_ref()),
            water.and_then(|water| water.from.as_ref()),
            water.and_then(|water| water.to.as_ref()),
        ]
    }

    /// The words what is written over it waits for: each name's, then, for a
    /// rise that is written, the one the water starts on.
    pub(crate) fn written_cues(&self) -> Vec<Option<&Cue>> {
        let rise = self.water.iter().filter(|water| water.shown);
        self.names
            .iter()
            .map(|name| name.cue.as_ref())
            .chain(rise.map(|water| water.from.as_ref()))
            .collect()
    }

    /// Everything written over it, as one text; empty with nothing.
    pub(crate) fn written(&self) -> String {
        let names = self.names.iter().map(|name| {
            let (latitude, longitude) = name.at.into();
            format!("{latitude},{longitude}:{}", name.text)
        });
        let rise = self.water.iter().filter(|water| water.shown);
        names
            .chain(rise.map(MapRise::text))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Changes each of its cues; one that `change` returns nothing for
    /// goes.
    pub fn change_cues(&mut self, mut change: impl FnMut(&Cue) -> Option<Cue>) {
        let route = self.route.as_mut();
        let water = self.water.as_mut();
        let ends = route
            .map(|route| [&mut route.from, &mut route.to])
            .into_iter()
            .chain(water.map(|water| [&mut water.from, &mut water.to]))
            .flatten();
        for cue in self.names.iter_mut().map(|name| &mut name.cue).chain(ends) {
            *cue = cue.as_ref().and_then(&mut change);
        }
    }

    /// Whether every word it waits for is still where it was.
    pub fn holds_words(&self, words: &SceneWords) -> bool {
        self.cues().all(|cue| cue.holds(words))
    }

    /// What it states about the world, for the value check: a name with a
    /// digit, and the metres of a rise that is written. In the order of
    /// [`Self::value_names`].
    pub(crate) fn values<'a>(&'a self, rise: &'a str) -> Vec<CompositionValue<'a>> {
        let names = self
            .names
            .iter()
            .filter(|name| holds_digit(&name.text))
            .map(|name| CompositionValue {
                field: ValueField::Text(&name.text),
                entry: name.entry,
            });
        let rise = self
            .water
            .as_ref()
            .filter(|water| water.shown)
            .map(|water| CompositionValue {
                field: ValueField::Text(rise),
                entry: water.entry,
            });
        names.chain(rise).collect()
    }

    /// The name each of its values is, by its place; `None` for the rise.
    pub fn value_names(&self) -> Vec<Option<usize>> {
        let names = (0..self.names.len())
            .filter(|at| holds_digit(&self.names[*at].text))
            .map(Some);
        let rise = self.water.iter().filter(|water| water.shown).map(|_| None);
        names.chain(rise).collect()
    }

    /// Everything Blender's drawing of it depends on, but when its words
    /// are said: names, the words themselves and what the centre is called
    /// are not in it.
    pub(crate) fn drawn(&self) -> String {
        let point = |point: GeoPoint| {
            let (latitude, longitude) = point.into();
            format!("{latitude},{longitude}")
        };
        let route = self.route.as_ref().map_or_else(String::new, |route| {
            let points: Vec<String> = route.points.iter().map(|at| point(*at)).collect();
            points.join(" ")
        });
        format!(
            "{};{};{};{:?};{:?};{route};{}",
            point(self.centre.at),
            self.width_km,
            self.height,
            self.colours,
            self.camera,
            self.water
                .as_ref()
                .map_or(0, |water| u32::from(water.metres)),
        )
    }
}

/// How a dossier entry's id is stored in what is typed of a 3D scene.
pub mod entry_id {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    use crate::DossierEntryId;

    pub fn serialize<S: Serializer>(id: &Option<DossierEntryId>, to: S) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => to.serialize_str(&id.to_string()),
            None => to.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        from: D,
    ) -> Result<Option<DossierEntryId>, D::Error> {
        Option::<String>::deserialize(from)?
            .map(|text| {
                text.parse::<uuid::Uuid>()
                    .map(DossierEntryId::from)
                    .map_err(|_| D::Error::custom("no entry's id"))
            })
            .transpose()
    }
}
