//! Where the names of a 3D scene point, frame by frame: worked out from the
//! same camera Blender was given, so that they land where the drawing has
//! their points.

use std::time::Duration;

use super::{Make, PlateOf, ThreeDScene, ThreeDWants};
use crate::{CameraPath, GroundGrid, Pose, scene_place};

/// How far down the camera looks at a 3D model, in degrees.
pub const MODEL_PITCH: f64 = 14.0;

/// A name, when it enters, and where it points in each frame.
#[derive(Debug, Clone, PartialEq)]
pub struct NameTrack {
    pub text: String,
    /// From the clip's start.
    pub enters: Duration,
    /// For each frame, the point from the left and the top edge as shares of
    /// the frame's sides, and how much of it is seen, from 0 to 1. `None`
    /// for a text that points at nothing.
    pub points: Option<Vec<(f64, f64, f64)>>,
}

/// Within this share of an edge, a point begins to go.
const EDGE: f64 = 0.04;

fn seen(at: Option<(f64, f64)>, much: f64) -> (f64, f64, f64) {
    let Some((x, y)) = at else {
        return (0.5, 0.5, 0.0);
    };
    let inside = x.min(1.0 - x).min(y).min(1.0 - y);
    (x, y, (inside / EDGE).clamp(0.0, 1.0) * much)
}

/// The names of `scene`, over the plate it has. `ground` is the grid of the
/// plate's own ground, for a map. `None` with no plate, or with no ground
/// for a map.
pub fn name_tracks(
    scene: &ThreeDScene,
    ground: Option<&GroundGrid>,
    wants: &ThreeDWants<'_>,
) -> Option<Vec<NameTrack>> {
    let plate = scene.plate()?;
    let enters = |cue: Option<&crate::Cue>| {
        cue.and_then(|cue| cue.time(wants.words))
            .unwrap_or_default()
    };
    match (&plate.of, scene.make()) {
        (PlateOf::Map { map: drawn, .. }, Make::Map) => {
            let map = scene.map()?;
            let ground = ground?;
            let path = CameraPath::of(drawn, ground, plate.size, plate.frames);
            let names = map.names.iter().map(|name| {
                let place = scene_place(drawn, ground, name.at);
                NameTrack {
                    text: name.text.clone(),
                    enters: enters(name.cue.as_ref()),
                    points: Some(
                        path.poses()
                            .iter()
                            .map(|pose| seen(pose.sees(place, plate.size), 1.0))
                            .collect(),
                    ),
                }
            });
            let rise = map.water.iter().filter(|water| water.shown);
            let rise = rise.map(|water| NameTrack {
                text: water.text(),
                enters: enters(water.from.as_ref()),
                points: None,
            });
            Some(names.chain(rise).collect())
        }
        (PlateOf::Model { shot, facts }, Make::Model) => {
            let moves = shot.moves(plate.frames);
            let distance = f64::from(facts.distance) / 1_000.0;
            let names = scene.model()?.names.iter().map(|name| {
                let [x, y, z] = name.at.map(|at| f64::from(at) / 1_000.0);
                let points = moves
                    .iter()
                    .map(|(turn, near)| {
                        let (sin, cos) = turn.to_radians().sin_cos();
                        let place = [x * cos - y * sin, x * sin + y * cos, z];
                        let pose = Pose::looking_at(
                            [0.0; 3],
                            distance * near,
                            0.0,
                            MODEL_PITCH.to_radians(),
                        );
                        seen(pose.sees(place, plate.size), faces(place))
                    })
                    .collect();
                NameTrack {
                    text: name.text.clone(),
                    enters: enters(name.cue.as_ref()),
                    points: Some(points),
                }
            });
            Some(names.collect())
        }
        // The plate is of the make the scene was before.
        _ => None,
    }
}

/// How much of a place of a turning model is seen from the camera, which
/// stands to the south: what is on its far side goes.
fn faces([x, y, _]: [f64; 3]) -> f64 {
    let far = x.hypot(y);
    if far < 0.12 {
        return 1.0;
    }
    ((0.45 - y / far) / 0.3).clamp(0.0, 1.0)
}
