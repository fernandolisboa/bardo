//! What the form of a 3D scene holds while it is typed: a map's fields and
//! a 3D model's, as text where they are typed, and what is wrong with them.
//! It is kept with the video while it is not saved (#953).

use std::path::PathBuf;

use bardo_domain::{
    BasisKind, Cue, DeclarationDraft, DossierEntryId, GeoPoint, MAP_LIMITS, MODEL_LIMITS, Make,
    MapCamera, MapCentre, MapColours, MapError, MapName, MapRise, MapRoute, MediaKind, ModelAction,
    ModelError, ModelLabel, ModelLight, ModelShot, ReliefMap, ThreeDScene, UiLanguage,
    composition_text, holds_digit,
};
use serde::{Deserialize, Serialize};

use super::ThreeDSceneError;
use crate::Text;
use crate::gazetteer::{self, Place};

/// How many places of the list are offered for what is typed.
const OFFERED: usize = 6;

/// A field that is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreeDField {
    Centre,
    Width,
    /// What name `0` of the map says, and where it points.
    Name(usize),
    NameAt(usize),
    /// Point `0` of the route.
    Stop(usize),
    /// How far the water rises, in metres.
    Metres,
    /// The angle a 3D model starts at.
    Angle,
    /// What name `0` of the 3D model says.
    Label(usize),
    /// What is declared of a file not brought in yet.
    FileDetail,
    FileCredit,
    FileNotice,
}

impl ThreeDField {
    /// Whether a place goes in it.
    pub fn is_place(self) -> bool {
        matches!(self, Self::Centre | Self::NameAt(_) | Self::Stop(_))
    }
}

/// What enters, starts or arrives on a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreeDCue {
    Name(usize),
    RouteFrom,
    RouteTo,
    WaterFrom,
    WaterTo,
    Label(usize),
}

/// What may name the dossier's entry it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreeDValue {
    Name(usize),
    Water,
    Label(usize),
}

/// A place as it is typed, and the point it was found at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaceDraft {
    pub text: String,
    /// `None` while what is typed is no place yet.
    pub at: Option<GeoPoint>,
}

/// A point as a place field shows it, and reads it back.
fn shown(at: GeoPoint) -> String {
    format!("{:.4}, {:.4}", at.latitude(), at.longitude())
}

impl PlaceDraft {
    pub fn point(at: GeoPoint) -> Self {
        Self {
            text: shown(at),
            at: Some(at),
        }
    }

    fn of(centre: &MapCentre) -> Self {
        Self {
            text: (centre.name.clone()).unwrap_or_else(|| shown(centre.at)),
            at: Some(centre.at),
        }
    }

    fn typed(&mut self, text: String) {
        if self.text != text {
            self.at = GeoPoint::parse(&text);
            self.text = text;
        }
    }

    fn is_blank(&self) -> bool {
        self.at.is_none() && self.text.trim().is_empty()
    }

    fn centre(&self) -> Option<MapCentre> {
        let text = self.text.trim();
        Some(MapCentre {
            name: GeoPoint::parse(text).is_none().then(|| text.to_owned()),
            at: self.at?,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NameDraft {
    pub text: String,
    pub place: PlaceDraft,
    pub cue: Option<Cue>,
    #[serde(default, with = "bardo_domain::entry_id")]
    pub entry: Option<DossierEntryId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteDraft {
    pub stops: Vec<PlaceDraft>,
    pub from: Option<Cue>,
    pub to: Option<Cue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WaterDraft {
    pub metres: String,
    pub shown: bool,
    pub from: Option<Cue>,
    pub to: Option<Cue>,
    #[serde(default, with = "bardo_domain::entry_id")]
    pub entry: Option<DossierEntryId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MapDraft {
    pub centre: PlaceDraft,
    pub width: String,
    /// `None` until it is picked: it follows the width.
    pub height: Option<u8>,
    pub colours: MapColours,
    pub camera: MapCamera,
    pub names: Vec<NameDraft>,
    pub route: Option<RouteDraft>,
    pub water: Option<WaterDraft>,
}

impl MapDraft {
    fn of(map: &ReliefMap) -> Self {
        Self {
            centre: PlaceDraft::of(&map.centre),
            width: map.width_km.to_string(),
            height: Some(map.height),
            colours: map.colours,
            camera: map.camera,
            names: (map.names.iter())
                .map(|name| NameDraft {
                    text: name.text.clone(),
                    place: PlaceDraft::point(name.at),
                    cue: name.cue.clone(),
                    entry: name.entry,
                })
                .collect(),
            route: map.route.as_ref().map(|route| RouteDraft {
                stops: route
                    .points
                    .iter()
                    .copied()
                    .map(PlaceDraft::point)
                    .collect(),
                from: route.from.clone(),
                to: route.to.clone(),
            }),
            water: map.water.as_ref().map(|water| WaterDraft {
                metres: water.metres.to_string(),
                shown: water.shown,
                from: water.from.clone(),
                to: water.to.clone(),
                entry: water.entry,
            }),
        }
    }

    fn width_km(&self) -> Option<u32> {
        number(&self.width)
            .filter(|width| (MAP_LIMITS.width_km.0..=MAP_LIMITS.width_km.1).contains(width))
    }

    /// How many times the real height it draws.
    pub fn height(&self) -> u8 {
        self.height.unwrap_or_else(|| {
            ReliefMap::starting_height(self.width_km().unwrap_or(MAP_LIMITS.width_km.0))
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LabelDraft {
    pub text: String,
    /// `None` until it is marked on the picture.
    pub at: Option<[i16; 3]>,
    pub cue: Option<Cue>,
    #[serde(default, with = "bardo_domain::entry_id")]
    pub entry: Option<DossierEntryId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelDraft {
    pub action: ModelAction,
    pub angle: String,
    pub light: ModelLight,
    pub ground: bool,
    pub names: Vec<LabelDraft>,
}

impl ModelDraft {
    fn of(shot: &ModelShot) -> Self {
        Self {
            action: shot.action,
            angle: shot.angle.to_string(),
            light: shot.light,
            ground: shot.ground,
            names: (shot.names.iter())
                .map(|name| LabelDraft {
                    text: name.text.clone(),
                    at: Some(name.at),
                    cue: name.cue.clone(),
                    entry: name.entry,
                })
                .collect(),
        }
    }
}

fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.trim().parse().ok()
}

/// What is wrong with a form: each field's, and the whole's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThreeDProblems {
    pub fields: Vec<(ThreeDField, Text)>,
    pub form: Option<Text>,
}

impl ThreeDProblems {
    pub fn field(&self, field: ThreeDField) -> Option<Text> {
        (self.fields.iter())
            .find(|(at, _)| *at == field)
            .map(|(_, problem)| *problem)
    }

    pub fn any(&self) -> bool {
        !self.fields.is_empty() || self.form.is_some()
    }
}

/// A 3D model's file chosen to come in, with what is declared of it. That
/// the user may use it is ticked each time, and never kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelFileDraft {
    pub path: PathBuf,
    /// The basis, by its code.
    pub basis: String,
    pub detail: String,
    pub credit: String,
    pub notice: String,
}

impl ModelFileDraft {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            basis: BasisKind::PublisherRules.code().to_owned(),
            ..Self::default()
        }
    }

    /// The bases a 3D model may be declared on: those of a picture.
    pub fn bases() -> impl Iterator<Item = BasisKind> {
        (BasisKind::ALL.into_iter()).filter(|basis| basis.takes(MediaKind::Picture))
    }

    pub fn basis(&self) -> BasisKind {
        BasisKind::from_code(&self.basis).unwrap_or(BasisKind::Other)
    }

    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    pub fn declaration(&self, confirmed: bool) -> DeclarationDraft {
        DeclarationDraft {
            basis: self.basis(),
            detail: self.detail.clone(),
            credit_line: self.credit.clone(),
            notice: self.notice.clone(),
            confirmed,
        }
    }
}

/// The form of a 3D scene. It holds both makes, so that looking at the other
/// one loses nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreeDDraft {
    pub map: MapDraft,
    /// `None` while the scene has no 3D model's file.
    pub model: Option<ModelDraft>,
    /// Another file, not brought in yet.
    pub file: Option<ModelFileDraft>,
}

impl ThreeDDraft {
    pub fn of(scene: &ThreeDScene) -> Self {
        Self {
            map: scene.map().map(MapDraft::of).unwrap_or_default(),
            model: scene.model().map(ModelDraft::of),
            file: None,
        }
    }

    /// The scene took another 3D model: what is typed for the one before
    /// stays, but its names, which pointed at the other.
    pub fn took_model(&mut self, scene: &ThreeDScene) {
        let typed = self.model.take();
        self.file = None;
        self.model = scene.model().map(|shot| {
            let now = ModelDraft::of(shot);
            match typed {
                Some(typed) => ModelDraft {
                    names: now.names,
                    ..typed
                },
                None => now,
            }
        });
    }

    /// As it is kept while it is not saved.
    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// `None` for what another version of Bardo kept in its own way.
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// The part of `make` as `other` has it.
    pub fn take(&mut self, make: Make, other: &Self) {
        match make {
            Make::Map => self.map = other.map.clone(),
            Make::Model => self.model = other.model.clone(),
            Make::Written => {}
        }
    }

    /// Whether the part of `make` says the same. A file not brought in yet
    /// has a way in of its own.
    pub fn same(&self, make: Make, other: &Self) -> bool {
        match make {
            Make::Map => self.map == other.map,
            Make::Model => self.model == other.model,
            // What it shows is typed in a form of its own.
            Make::Written => true,
        }
    }

    /// Every field that is typed in the form of `make`.
    pub fn fields(&self, make: Make) -> Vec<ThreeDField> {
        let map = &self.map;
        match make {
            Make::Map => [ThreeDField::Centre, ThreeDField::Width]
                .into_iter()
                .chain(
                    (0..map.names.len())
                        .flat_map(|at| [ThreeDField::Name(at), ThreeDField::NameAt(at)]),
                )
                .chain(
                    (0..map.route.as_ref().map_or(0, |route| route.stops.len()))
                        .map(ThreeDField::Stop),
                )
                .chain(map.water.as_ref().map(|_| ThreeDField::Metres))
                .collect(),
            Make::Model => (self.file.iter())
                .flat_map(|_| {
                    [
                        ThreeDField::FileDetail,
                        ThreeDField::FileCredit,
                        ThreeDField::FileNotice,
                    ]
                })
                .chain(self.model.iter().flat_map(|model| {
                    std::iter::once(ThreeDField::Angle)
                        .chain((0..model.names.len()).map(ThreeDField::Label))
                }))
                .collect(),
            Make::Written => Vec::new(),
        }
    }

    fn place(&self, field: ThreeDField) -> Option<&PlaceDraft> {
        match field {
            ThreeDField::Centre => Some(&self.map.centre),
            ThreeDField::NameAt(at) => self.map.names.get(at).map(|name| &name.place),
            ThreeDField::Stop(at) => self.map.route.as_ref()?.stops.get(at),
            _ => None,
        }
    }

    fn place_mut(&mut self, field: ThreeDField) -> Option<&mut PlaceDraft> {
        match field {
            ThreeDField::Centre => Some(&mut self.map.centre),
            ThreeDField::NameAt(at) => self.map.names.get_mut(at).map(|name| &mut name.place),
            ThreeDField::Stop(at) => self.map.route.as_mut()?.stops.get_mut(at),
            _ => None,
        }
    }

    fn typed_mut(&mut self, field: ThreeDField) -> Option<&mut String> {
        match field {
            ThreeDField::Width => Some(&mut self.map.width),
            ThreeDField::Name(at) => self.map.names.get_mut(at).map(|name| &mut name.text),
            ThreeDField::Metres => self.map.water.as_mut().map(|water| &mut water.metres),
            ThreeDField::Angle => self.model.as_mut().map(|model| &mut model.angle),
            ThreeDField::Label(at) => {
                (self.model.as_mut()?.names.get_mut(at)).map(|name| &mut name.text)
            }
            ThreeDField::FileDetail => self.file.as_mut().map(|file| &mut file.detail),
            ThreeDField::FileCredit => self.file.as_mut().map(|file| &mut file.credit),
            ThreeDField::FileNotice => self.file.as_mut().map(|file| &mut file.notice),
            _ => None,
        }
    }

    pub fn text(&self, field: ThreeDField) -> &str {
        match field {
            ThreeDField::Width => &self.map.width,
            ThreeDField::Name(at) => self.map.names.get(at).map_or("", |name| &name.text),
            ThreeDField::Metres => self.map.water.as_ref().map_or("", |water| &water.metres),
            ThreeDField::Angle => self.model.as_ref().map_or("", |model| &model.angle),
            ThreeDField::Label(at) => (self.model.as_ref())
                .and_then(|model| model.names.get(at))
                .map_or("", |name| &name.text),
            ThreeDField::FileDetail => self.file.as_ref().map_or("", |file| &file.detail),
            ThreeDField::FileCredit => self.file.as_ref().map_or("", |file| &file.credit),
            ThreeDField::FileNotice => self.file.as_ref().map_or("", |file| &file.notice),
            place => self.place(place).map_or("", |place| &place.text),
        }
    }

    pub fn set_text(&mut self, field: ThreeDField, text: String) {
        if let Some(place) = self.place_mut(field) {
            place.typed(text);
        } else if let Some(typed) = self.typed_mut(field) {
            *typed = text;
        }
    }

    /// The places of Bardo's list that what is typed in `field` may be;
    /// none once it is a place.
    pub fn offers(&self, field: ThreeDField) -> Vec<&'static Place> {
        (self.place(field))
            .filter(|place| place.at.is_none())
            .map(|place| gazetteer::search(&place.text, OFFERED))
            .unwrap_or_default()
    }

    /// `place` is the one meant by what is typed in `field`. Around a centre
    /// the map takes the width that suits it, unless one was typed; a name
    /// says the place's, unless it says something.
    pub fn choose(&mut self, field: ThreeDField, place: &Place, language: UiLanguage) {
        let name = place.name(language).to_owned();
        if let Some(draft) = self.place_mut(field) {
            *draft = PlaceDraft {
                text: name.clone(),
                at: Some(place.at),
            };
        }
        match field {
            ThreeDField::Centre if self.map.width.trim().is_empty() => {
                self.map.width = place.kind.starting_width().to_string();
            }
            ThreeDField::NameAt(at) => {
                if let Some(draft) = self.map.names.get_mut(at)
                    && draft.text.trim().is_empty()
                {
                    draft.text = name;
                }
            }
            _ => {}
        }
    }

    /// `at` was marked on the map for `field`.
    pub fn mark(&mut self, field: ThreeDField, at: GeoPoint) {
        if let Some(place) = self.place_mut(field) {
            *place = PlaceDraft::point(at);
        }
    }

    /// Where the place in `field` is, once it is one.
    pub fn at(&self, field: ThreeDField) -> Option<GeoPoint> {
        self.place(field)?.at
    }

    fn cue_mut(&mut self, slot: ThreeDCue) -> Option<&mut Option<Cue>> {
        Some(match slot {
            ThreeDCue::Name(at) => &mut self.map.names.get_mut(at)?.cue,
            ThreeDCue::RouteFrom => &mut self.map.route.as_mut()?.from,
            ThreeDCue::RouteTo => &mut self.map.route.as_mut()?.to,
            ThreeDCue::WaterFrom => &mut self.map.water.as_mut()?.from,
            ThreeDCue::WaterTo => &mut self.map.water.as_mut()?.to,
            ThreeDCue::Label(at) => &mut self.model.as_mut()?.names.get_mut(at)?.cue,
        })
    }

    pub fn cue(&self, slot: ThreeDCue) -> Option<&Cue> {
        match slot {
            ThreeDCue::Name(at) => self.map.names.get(at)?.cue.as_ref(),
            ThreeDCue::RouteFrom => self.map.route.as_ref()?.from.as_ref(),
            ThreeDCue::RouteTo => self.map.route.as_ref()?.to.as_ref(),
            ThreeDCue::WaterFrom => self.map.water.as_ref()?.from.as_ref(),
            ThreeDCue::WaterTo => self.map.water.as_ref()?.to.as_ref(),
            ThreeDCue::Label(at) => self.model.as_ref()?.names.get(at)?.cue.as_ref(),
        }
    }

    pub fn set_cue(&mut self, slot: ThreeDCue, cue: Option<Cue>) {
        if let Some(slot) = self.cue_mut(slot) {
            *slot = cue;
        }
    }

    /// Whether word `at` is one `slot` may wait for: what ends never ends
    /// before it starts.
    pub fn may_wait(&self, slot: ThreeDCue, at: usize) -> bool {
        let other = |slot| self.cue(slot).map(|cue| cue.at);
        match slot {
            ThreeDCue::RouteFrom => other(ThreeDCue::RouteTo).is_none_or(|to| at < to),
            ThreeDCue::RouteTo => other(ThreeDCue::RouteFrom).is_none_or(|from| at > from),
            ThreeDCue::WaterFrom => other(ThreeDCue::WaterTo).is_none_or(|to| at < to),
            ThreeDCue::WaterTo => other(ThreeDCue::WaterFrom).is_none_or(|from| at > from),
            ThreeDCue::Name(_) | ThreeDCue::Label(_) => true,
        }
    }

    /// Whether `value` shows a number, which may name where it comes from.
    pub fn shows_a_number(&self, value: ThreeDValue) -> bool {
        match value {
            ThreeDValue::Name(at) => holds_digit(self.text(ThreeDField::Name(at))),
            ThreeDValue::Label(at) => holds_digit(self.text(ThreeDField::Label(at))),
            ThreeDValue::Water => self.map.water.as_ref().is_some_and(|water| water.shown),
        }
    }

    pub fn entry(&self, value: ThreeDValue) -> Option<DossierEntryId> {
        match value {
            ThreeDValue::Name(at) => self.map.names.get(at)?.entry,
            ThreeDValue::Water => self.map.water.as_ref()?.entry,
            ThreeDValue::Label(at) => self.model.as_ref()?.names.get(at)?.entry,
        }
    }

    pub fn set_entry(&mut self, value: ThreeDValue, entry: Option<DossierEntryId>) {
        let slot = match value {
            ThreeDValue::Name(at) => self.map.names.get_mut(at).map(|name| &mut name.entry),
            ThreeDValue::Water => self.map.water.as_mut().map(|water| &mut water.entry),
            ThreeDValue::Label(at) => (self.model.as_mut())
                .and_then(|model| model.names.get_mut(at))
                .map(|name| &mut name.entry),
        };
        if let Some(slot) = slot {
            *slot = entry;
        }
    }

    pub fn can_add_name(&self, make: Make) -> bool {
        match make {
            Make::Map => self.map.names.len() < MAP_LIMITS.names,
            Make::Model => {
                (self.model.as_ref()).is_some_and(|model| model.names.len() < MODEL_LIMITS.names)
            }
            Make::Written => false,
        }
    }

    pub fn add_name(&mut self, make: Make) {
        if !self.can_add_name(make) {
            return;
        }
        match make {
            Make::Map => self.map.names.push(NameDraft::default()),
            Make::Model => {
                (self.model.iter_mut()).for_each(|model| model.names.push(LabelDraft::default()))
            }
            Make::Written => {}
        }
    }

    pub fn remove_name(&mut self, make: Make, at: usize) {
        match (make, self.model.as_mut()) {
            (Make::Map, _) if at < self.map.names.len() => {
                self.map.names.remove(at);
            }
            (Make::Model, Some(model)) if at < model.names.len() => {
                model.names.remove(at);
            }
            _ => {}
        }
    }

    /// Turns the route on, at the two points it needs, or off.
    pub fn set_route(&mut self, on: bool) {
        self.map.route = on.then(|| RouteDraft {
            stops: vec![PlaceDraft::default(); MAP_LIMITS.route.0],
            from: None,
            to: None,
        });
        if !on && self.map.camera == MapCamera::FollowRoute {
            self.map.camera = MapCamera::default();
        }
    }

    pub fn can_add_stop(&self) -> bool {
        (self.map.route.as_ref()).is_some_and(|route| route.stops.len() < MAP_LIMITS.route.1)
    }

    pub fn can_remove_stop(&self) -> bool {
        (self.map.route.as_ref()).is_some_and(|route| route.stops.len() > MAP_LIMITS.route.0)
    }

    pub fn add_stop(&mut self) {
        if self.can_add_stop()
            && let Some(route) = &mut self.map.route
        {
            route.stops.push(PlaceDraft::default());
        }
    }

    pub fn remove_stop(&mut self, at: usize) {
        if self.can_remove_stop()
            && let Some(route) = &mut self.map.route
            && at < route.stops.len()
        {
            route.stops.remove(at);
        }
    }

    pub fn set_water(&mut self, on: bool) {
        self.map.water = on.then(WaterDraft::default);
    }

    /// The map it makes, or what is wrong with each of its fields.
    pub fn to_map(&self) -> Result<ReliefMap, ThreeDProblems> {
        let mut problems = ThreeDProblems::default();
        let mut wrong = |field, text| problems.fields.push((field, text));
        let draft = &self.map;
        let unplaced = |place: &PlaceDraft| match place.is_blank() {
            true => Text::ComposedProblemRequired,
            false => Text::ThreeDPlaceUnknown,
        };
        let centre = draft.centre.centre();
        match &centre {
            Some(centre) if centre.at.latitude().abs() > f64::from(MAP_LIMITS.latitude) => {
                wrong(ThreeDField::Centre, Text::ThreeDMapCentreBad);
            }
            Some(_) => {}
            None => wrong(ThreeDField::Centre, unplaced(&draft.centre)),
        }
        let width = draft.width_km();
        if width.is_none() {
            wrong(ThreeDField::Width, Text::ThreeDMapWidthBad);
        }
        // Whatever else is wrong, each place says whether it is on the map.
        let bounds = centre.clone().zip(width);
        let bounds = bounds.map(|(centre, width)| ReliefMap::around(centre, width));
        let outside = |at: GeoPoint| bounds.as_ref().is_some_and(|map| !map.holds(at));
        let mut names = Vec::new();
        for (index, name) in draft.names.iter().enumerate() {
            let text = composition_text(&name.text, MAP_LIMITS.name);
            if text.is_err() {
                wrong(ThreeDField::Name(index), Text::ThreeDNameBad);
            }
            match name.place.at {
                None => wrong(ThreeDField::NameAt(index), unplaced(&name.place)),
                Some(at) if outside(at) => {
                    wrong(ThreeDField::NameAt(index), Text::ThreeDMapNameOutside);
                }
                Some(_) => {}
            }
            names.extend(text.ok().zip(name.place.at).map(|(text, at)| MapName {
                text,
                at,
                cue: name.cue.clone(),
                entry: name.entry,
            }));
        }
        let route = draft.route.as_ref().map(|route| {
            for (index, stop) in route.stops.iter().enumerate() {
                match stop.at {
                    None => wrong(ThreeDField::Stop(index), unplaced(stop)),
                    Some(at) if outside(at) => {
                        wrong(ThreeDField::Stop(index), Text::ThreeDMapRouteOutside);
                    }
                    Some(_) => {}
                }
            }
            MapRoute {
                points: route.stops.iter().filter_map(|stop| stop.at).collect(),
                from: route.from.clone(),
                to: route.to.clone(),
            }
        });
        let water = draft.water.as_ref().map(|water| {
            let metres = number(&water.metres)
                .filter(|metres| (MAP_LIMITS.rise.0..=MAP_LIMITS.rise.1).contains(metres));
            if metres.is_none() {
                wrong(ThreeDField::Metres, Text::ThreeDMapRiseBad);
            }
            MapRise {
                metres: metres.unwrap_or(MAP_LIMITS.rise.0),
                shown: water.shown,
                from: water.from.clone(),
                to: water.to.clone(),
                entry: water.entry,
            }
        });
        let Some(around) = bounds.filter(|_| !problems.any()) else {
            return Err(problems);
        };
        let map = ReliefMap {
            height: draft.height(),
            colours: draft.colours,
            names,
            route,
            water,
            camera: draft.camera,
            ..around
        };
        match map.check() {
            Ok(()) => Ok(map),
            Err(error) => Err(of_the_form(error)),
        }
    }

    /// The map as far as it is filled in, for its preview: what is wrong is
    /// left out. `None` with no centre or width.
    pub fn preview_map(&self) -> Option<ReliefMap> {
        let draft = &self.map;
        let mut map = ReliefMap::around(draft.centre.centre()?, draft.width_km()?);
        map.height = draft.height();
        map.colours = draft.colours;
        map.names = (draft.names.iter())
            .filter_map(|name| {
                Some(MapName {
                    text: name.text.trim().to_owned(),
                    at: name.place.at.filter(|at| map.holds(*at))?,
                    cue: name.cue.clone(),
                    entry: None,
                })
            })
            .collect();
        let points: Vec<GeoPoint> = (draft.route.iter().flat_map(|route| &route.stops))
            .filter_map(|stop| stop.at)
            .filter(|at| map.holds(*at))
            .collect();
        map.route = (draft.route.as_ref())
            .filter(|_| points.len() >= MAP_LIMITS.route.0)
            .map(|route| MapRoute {
                points,
                from: route.from.clone(),
                to: route.to.clone(),
            });
        map.water = (draft.water.as_ref())
            .and_then(|water| number(&water.metres))
            .filter(|metres| (MAP_LIMITS.rise.0..=MAP_LIMITS.rise.1).contains(metres))
            .map(|metres| MapRise {
                metres,
                shown: false,
                from: None,
                to: None,
                entry: None,
            });
        Some(map)
    }

    /// The 3D model it makes of the file of `kept`, or what is wrong with
    /// each of its fields.
    pub fn to_model(&self, kept: &ModelShot) -> Result<ModelShot, ThreeDProblems> {
        let mut problems = ThreeDProblems::default();
        let Some(draft) = &self.model else {
            return Ok(kept.clone());
        };
        let angle = number(&draft.angle).filter(|angle: &u16| *angle < 360);
        if angle.is_none() {
            problems
                .fields
                .push((ThreeDField::Angle, Text::ThreeDModelAngleBad));
        }
        let mut names = Vec::new();
        for (index, name) in draft.names.iter().enumerate() {
            let text = composition_text(&name.text, MODEL_LIMITS.name);
            let wrong = match (&text, name.at) {
                (Err(_), _) => Some(Text::ThreeDNameBad),
                (Ok(_), None) => Some(Text::ThreeDLabelUnmarked),
                _ => None,
            };
            (problems.fields).extend(wrong.map(|wrong| (ThreeDField::Label(index), wrong)));
            names.extend(text.ok().zip(name.at).map(|(text, at)| ModelLabel {
                text,
                at,
                cue: name.cue.clone(),
                entry: name.entry,
            }));
        }
        let Some(angle) = angle.filter(|_| !problems.any()) else {
            return Err(problems);
        };
        let shot = ModelShot {
            action: draft.action,
            angle,
            light: draft.light,
            ground: draft.ground,
            names,
            ..kept.clone()
        };
        match shot.check() {
            Ok(()) => Ok(shot),
            Err(error) => Err(of_the_form(error)),
        }
    }

    /// What is typed in it, a text a line: what a notice shows of one that
    /// is not saved.
    pub fn said(&self) -> String {
        let all = [Make::Map, Make::Model];
        let texts = all
            .into_iter()
            .flat_map(|make| (self.fields(make).into_iter()).map(|field| self.text(field).trim()));
        texts
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn of_the_form(error: impl Into<ThreeDSceneError>) -> ThreeDProblems {
    ThreeDProblems {
        fields: Vec::new(),
        form: Some(error.into().message()),
    }
}

const _: fn(MapError) -> ThreeDProblems = of_the_form;
const _: fn(ModelError) -> ThreeDProblems = of_the_form;

#[cfg(test)]
mod tests {
    use super::*;

    fn place(typed: &str) -> &'static Place {
        gazetteer::search(typed, 1)[0]
    }

    #[test]
    fn choosing_a_place_fills_the_width_and_the_name_it_lacks() {
        let mut draft = ThreeDDraft::default();
        draft.set_text(ThreeDField::Centre, "Mount Ever".into());
        assert!(draft.at(ThreeDField::Centre).is_none());
        let offers = draft.offers(ThreeDField::Centre);
        draft.choose(ThreeDField::Centre, offers[0], UiLanguage::EnUs);
        let width = offers[0].kind.starting_width();
        assert_eq!(draft.text(ThreeDField::Width), width.to_string());
        assert!(draft.offers(ThreeDField::Centre).is_empty());
        let map = draft.to_map().unwrap();
        assert_eq!(map.width_km, width);
        assert_eq!(map.height, ReliefMap::starting_height(width));
        assert_eq!(
            map.centre.name.as_deref(),
            Some(draft.text(ThreeDField::Centre))
        );

        draft.add_name(Make::Map);
        draft.choose(ThreeDField::NameAt(0), offers[0], UiLanguage::PtBr);
        assert_eq!(
            draft.text(ThreeDField::Name(0)),
            offers[0].name(UiLanguage::PtBr)
        );
        draft.set_text(ThreeDField::Name(0), "8,849 m".into());
        draft.choose(ThreeDField::NameAt(0), offers[0], UiLanguage::EnUs);
        assert_eq!(draft.text(ThreeDField::Name(0)), "8,849 m");
        assert!(draft.shows_a_number(ThreeDValue::Name(0)));
        // A width already typed stays.
        draft.choose(ThreeDField::Centre, place("Lisbon"), UiLanguage::EnUs);
        assert_eq!(draft.text(ThreeDField::Width), width.to_string());
    }

    #[test]
    fn a_place_is_typed_as_coordinates_or_marked_and_a_change_of_it_asks_again() {
        let mut draft = ThreeDDraft::default();
        draft.set_text(ThreeDField::Centre, "36.1, -112.1".into());
        draft.set_text(ThreeDField::Width, " 60 ".into());
        let map = draft.to_map().unwrap();
        assert_eq!((map.centre.name, map.width_km), (None, 60));
        draft.add_name(Make::Map);
        let at = GeoPoint::new(36.05, -112.2).unwrap();
        draft.mark(ThreeDField::NameAt(0), at);
        assert_eq!(draft.at(ThreeDField::NameAt(0)), Some(at));
        draft.set_text(ThreeDField::NameAt(0), "36.05, -112.2 x".into());
        assert_eq!(draft.at(ThreeDField::NameAt(0)), None);
        let problems = draft.to_map().unwrap_err();
        assert_eq!(
            problems.field(ThreeDField::NameAt(0)),
            Some(Text::ThreeDPlaceUnknown)
        );
        assert_eq!(
            problems.field(ThreeDField::Name(0)),
            Some(Text::ThreeDNameBad)
        );
        // What is wrong is left out of the preview, not the rest.
        assert!(draft.preview_map().unwrap().names.is_empty());
    }

    #[test]
    fn each_problem_is_said_on_its_field() {
        let mut draft = ThreeDDraft::default();
        let empty = draft.to_map().unwrap_err();
        assert_eq!(
            empty.fields,
            [
                (ThreeDField::Centre, Text::ComposedProblemRequired),
                (ThreeDField::Width, Text::ThreeDMapWidthBad),
            ]
        );
        draft.set_text(ThreeDField::Centre, "85, 10".into());
        draft.set_text(ThreeDField::Width, "1501".into());
        let bad = draft.to_map().unwrap_err();
        assert_eq!(
            bad.field(ThreeDField::Centre),
            Some(Text::ThreeDMapCentreBad)
        );
        assert_eq!(bad.field(ThreeDField::Width), Some(Text::ThreeDMapWidthBad));
        draft.set_text(ThreeDField::Centre, "45, 10".into());
        draft.set_text(ThreeDField::Width, "50".into());
        draft.set_route(true);
        draft.set_text(ThreeDField::Stop(0), "45.1, 10".into());
        draft.set_text(ThreeDField::Stop(1), "47, 10".into());
        draft.set_water(true);
        draft.set_text(ThreeDField::Metres, "0".into());
        let bad = draft.to_map().unwrap_err();
        assert_eq!(
            bad.fields,
            [
                (ThreeDField::Stop(1), Text::ThreeDMapRouteOutside),
                (ThreeDField::Metres, Text::ThreeDMapRiseBad),
            ]
        );
        draft.map.camera = MapCamera::FollowRoute;
        draft.set_route(false);
        assert_eq!(draft.map.camera, MapCamera::FlyIn);
    }

    #[test]
    fn what_a_scene_keeps_goes_through_the_form_and_its_kept_text_unchanged() {
        let mut map = ReliefMap::around(place("Rio de Janeiro").centre(UiLanguage::PtBr), 80);
        let cue = |at, word: &str| {
            Some(Cue {
                at,
                word: word.into(),
            })
        };
        let at = GeoPoint::new(-22.95, -43.21).unwrap();
        map.names.push(MapName {
            text: "Corcovado".into(),
            at,
            cue: cue(2, "morro"),
            entry: Some(DossierEntryId::new()),
        });
        map.route = Some(MapRoute {
            points: vec![map.centre.at, at],
            from: cue(1, "de"),
            to: cue(4, "ate"),
        });
        map.water = Some(MapRise {
            metres: 7,
            shown: true,
            from: None,
            to: cue(5, "sobe"),
            entry: None,
        });
        map.camera = MapCamera::FollowRoute;
        map.check().unwrap();
        let mut scene = ThreeDScene::new(Make::Map, bardo_domain::SceneKind::Drawn);
        scene.set_map(map.clone());
        let draft = ThreeDDraft::of(&scene);
        assert_eq!(draft.to_map().unwrap(), map);
        assert_eq!(ThreeDDraft::read(&draft.to_text()).as_ref(), Some(&draft));
        assert_eq!(ThreeDDraft::read("{\"novel\":1}"), None);
        assert!(draft.may_wait(ThreeDCue::RouteTo, 2));
        assert!(!draft.may_wait(ThreeDCue::RouteTo, 1));
        assert!(!draft.may_wait(ThreeDCue::WaterFrom, 5));
    }
}
