//! Relief maps (#735, docs/spec/3d-scenes.md § *Relief map*): what a map is
//! made of, as typed data, the ground it is drawn from, the camera that
//! films it and where each of its points falls in the frame. Bardo works all
//! of it out here, and Blender only draws what it is told: so the names
//! written over the drawn frames land where the drawing has their points,
//! and changing one draws nothing again.

mod camera;
mod ground;
mod map;
mod survey;
#[cfg(test)]
mod tests;

pub use camera::{
    CameraPath, Pose, SCENE_UNITS, UnseenPlaces, drawn_between, frame_halves, scene_place,
    unseen_places,
};
pub use ground::{GROUND_SHARE, Ground, GroundArea, GroundGrid, NotAGrid};
pub use map::entry_id;
pub use map::{
    MAP_LIMITS, MapCamera, MapCentre, MapColours, MapError, MapLimits, MapName, MapRise, MapRoute,
    ReliefMap,
};
pub use survey::Survey;

use serde::{Deserialize, Serialize};

/// The mean radius of the Earth.
const EARTH_KM: f64 = 6_371.008_8;

/// A point of the Earth, in millionths of a degree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "(i32, i32)", into = "(i32, i32)")]
pub struct GeoPoint {
    latitude: i32,
    longitude: i32,
}

impl From<(i32, i32)> for GeoPoint {
    fn from((latitude, longitude): (i32, i32)) -> Self {
        Self {
            latitude,
            longitude,
        }
    }
}

impl From<GeoPoint> for (i32, i32) {
    fn from(point: GeoPoint) -> Self {
        (point.latitude, point.longitude)
    }
}

impl GeoPoint {
    /// `None` for what is no point of the Earth.
    pub fn new(latitude: f64, longitude: f64) -> Option<Self> {
        let point = Self {
            latitude: (latitude * 1e6).round() as i32,
            longitude: (longitude * 1e6).round() as i32,
        };
        (latitude.is_finite() && longitude.is_finite() && point.is_on_earth()).then_some(point)
    }

    /// Reads two numbers as people write them: *36.1, -112.1*, or with
    /// decimal commas *36,1; -112,1*.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().replace('−', "-");
        let (latitude, longitude) = match text.split_once(';') {
            Some(two) => two,
            None => match text.matches(',').count() {
                1 => text.split_once(',')?,
                // *36,1, -112,1*
                3 => {
                    let at = text.match_indices(',').nth(1)?.0;
                    (&text[..at], &text[at + 1..])
                }
                _ => text.split_once(char::is_whitespace)?,
            },
        };
        let number = |text: &str| text.trim().replace(',', ".").parse::<f64>().ok();
        Self::new(number(latitude)?, number(longitude)?)
    }

    fn is_on_earth(self) -> bool {
        self.latitude.abs() <= 90_000_000 && self.longitude.abs() <= 180_000_000
    }

    pub fn latitude(self) -> f64 {
        f64::from(self.latitude) / 1e6
    }

    pub fn longitude(self) -> f64 {
        f64::from(self.longitude) / 1e6
    }

    /// Where `other` lies from here, in kilometres to the east and to the
    /// north, as a map around here shows it: straight ahead and as far as
    /// it is (the azimuthal equidistant projection).
    pub fn to(self, other: GeoPoint) -> (f64, f64) {
        let (lat0, lat) = (self.latitude().to_radians(), other.latitude().to_radians());
        let turn = (other.longitude() - self.longitude()).to_radians();
        let cos = lat0.sin() * lat.sin() + lat0.cos() * lat.cos() * turn.cos();
        let far = cos.clamp(-1.0, 1.0).acos();
        let scale = match far.sin() {
            small if small.abs() < 1e-12 => 1.0,
            sin => far / sin,
        };
        (
            EARTH_KM * scale * lat.cos() * turn.sin(),
            EARTH_KM * scale * (lat0.cos() * lat.sin() - lat0.sin() * lat.cos() * turn.cos()),
        )
    }

    /// The latitude and longitude `east` and `north` kilometres from here:
    /// [`Self::to`], backwards.
    pub fn from_here(self, east: f64, north: f64) -> (f64, f64) {
        let far = east.hypot(north);
        if far < 1e-9 {
            return (self.latitude(), self.longitude());
        }
        let (angle, lat0) = (far / EARTH_KM, self.latitude().to_radians());
        let sin = angle.cos() * lat0.sin() + north * angle.sin() * lat0.cos() / far;
        let turn = (east * angle.sin())
            .atan2(far * lat0.cos() * angle.cos() - north * lat0.sin() * angle.sin());
        let longitude = self.longitude() + turn.to_degrees();
        (
            sin.clamp(-1.0, 1.0).asin().to_degrees(),
            (longitude + 180.0).rem_euclid(360.0) - 180.0,
        )
    }
}
