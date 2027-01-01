use std::time::Duration;

use super::*;
use crate::{Cue, DossierEntryId, SceneWord, SceneWords};

const VERTICAL: (u32, u32) = (1080, 1920);
const WIDE: (u32, u32) = (1920, 1080);

fn canyon() -> ReliefMap {
    let at = GeoPoint::new(36.1, -112.1).unwrap();
    ReliefMap::around(
        MapCentre {
            name: Some("Grand Canyon".into()),
            at,
        },
        60,
    )
}

fn name(text: &str, at: GeoPoint) -> MapName {
    MapName {
        text: text.into(),
        at,
        cue: None,
        entry: None,
    }
}

fn near(map: &ReliefMap, east: f64, north: f64) -> GeoPoint {
    let (latitude, longitude) = map.centre.at.from_here(east, north);
    GeoPoint::new(latitude, longitude).unwrap()
}

/// Hills up to `high` metres.
fn hills(high: f32) -> GroundGrid {
    let side = 97;
    let heights = (0..side * side)
        .map(|at| {
            let (x, y) = ((at % side) as f32, (at / side) as f32);
            high * (0.5 + 0.5 * (x * 0.31).sin() * (y * 0.23).cos())
        })
        .collect();
    GroundGrid::new(side, heights, vec![false; side * side], 0.0).unwrap()
}

#[test]
fn coordinates_are_read_as_people_write_them() {
    let canyon = GeoPoint::new(36.1, -112.1);
    for text in [
        "36.1, -112.1",
        "36.1 -112.1",
        "36,1; -112,1",
        "36,1, -112,1",
        " 36.1,−112.1 ",
    ] {
        assert_eq!(GeoPoint::parse(text), canyon, "{text}");
    }
    for text in [
        "",
        "36.1",
        "91, 0",
        "0, 181",
        "north, west",
        "NaN, 0",
        "1,2,3",
    ] {
        assert_eq!(GeoPoint::parse(text), None, "{text}");
    }
}

#[test]
fn a_place_goes_to_the_map_and_back() {
    let from = GeoPoint::new(-16.5, 179.9).unwrap();
    // Across the line where the days change.
    let (latitude, longitude) = from.from_here(120.0, -80.0);
    assert!(longitude < -178.0);
    let (east, north) = from.to(GeoPoint::new(latitude, longitude).unwrap());
    assert!(
        (east - 120.0).abs() < 0.01 && (north + 80.0).abs() < 0.01,
        "{east} {north}"
    );
}

#[test]
fn a_map_refuses_what_it_cannot_draw() {
    let map = canyon();
    assert_eq!(map.check(), Ok(()));
    assert_eq!(map.height, 2);
    let with = |change: &dyn Fn(&mut ReliefMap)| {
        let mut map = canyon();
        change(&mut map);
        map.check()
    };
    let far = near(&map, 31.0, 0.0);
    let inside = near(&map, 29.0, -29.0);
    assert_eq!(
        with(&|map| map.centre.at = GeoPoint::new(81.0, 0.0).unwrap()),
        Err(MapError::Centre)
    );
    assert_eq!(with(&|map| map.width_km = 4), Err(MapError::Width));
    assert_eq!(with(&|map| map.height = 11), Err(MapError::Height));
    assert_eq!(
        with(&|map| map.names = vec![name("Rim", inside); 7]),
        Err(MapError::TooManyNames)
    );
    assert_eq!(
        with(&|map| map.names = vec![name("Rim", inside), name("  ", inside)]),
        Err(MapError::Name(1))
    );
    assert_eq!(
        with(&|map| map.names = vec![name("Rim", far)]),
        Err(MapError::NameOutside(0))
    );
    assert_eq!(
        with(&|map| map.camera = MapCamera::FollowRoute),
        Err(MapError::NoRoute)
    );
    let route = |points: Vec<GeoPoint>| MapRoute {
        points,
        from: None,
        to: None,
    };
    assert_eq!(
        with(&|map| map.route = Some(route(vec![inside]))),
        Err(MapError::RouteLength)
    );
    assert_eq!(
        with(&|map| map.route = Some(route(vec![inside, far]))),
        Err(MapError::RouteOutside(1))
    );
    let rise = MapRise {
        metres: 0,
        shown: false,
        from: None,
        to: None,
        entry: None,
    };
    assert_eq!(
        with(&|map| map.water = Some(rise.clone())),
        Err(MapError::Rise)
    );
}

#[test]
fn a_map_is_stored_whole_or_refused_whole() {
    let mut map = canyon();
    map.names = vec![MapName {
        cue: Some(Cue {
            at: 2,
            word: "canyon".into(),
        }),
        entry: Some(DossierEntryId::new()),
        ..name("1,857 m", map.centre.at)
    }];
    let text = serde_json::to_string(&map).unwrap();
    assert_eq!(serde_json::from_str::<ReliefMap>(&text).unwrap(), map);
    let more = text.replacen('{', "{\"script\":\"import os\",", 1);
    assert!(serde_json::from_str::<ReliefMap>(&more).is_err());
}

#[test]
fn what_is_drawn_leaves_out_what_is_written_over_it() {
    let map = canyon();
    let mut named = map.clone();
    named.names = vec![name("Rim", map.centre.at)];
    named.centre.name = None;
    assert_eq!(named.drawn(), map.drawn());
    let mut higher = map.clone();
    higher.height = 3;
    assert_ne!(higher.drawn(), map.drawn());
}

#[test]
fn a_grid_is_kept_and_read_again() {
    let side = 9;
    let heights: Vec<f32> = (0..81).map(|at| at as f32 * 100.0 - 3_000.0).collect();
    let sea: Vec<bool> = (0..81).map(|at| at < 30).collect();
    let grid = GroundGrid::new(side, heights, sea.clone(), 0.0).unwrap();
    let bytes = grid.to_bytes();
    let read = GroundGrid::read(&bytes).unwrap();
    assert_eq!(read.sea(), sea);
    for (a, b) in read.heights().iter().zip(grid.heights()) {
        assert!((a - b).abs() < 0.2, "{a} {b}");
    }
    assert_eq!(grid.range(), (0.0, 5_000.0));
    for cut in [0, 7, 19, 20, bytes.len() - 1] {
        assert_eq!(GroundGrid::read(&bytes[..cut]), Err(NotAGrid));
    }
    let mut wrong = bytes.clone();
    wrong[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(GroundGrid::read(&wrong), Err(NotAGrid));
    let mut wrong = bytes;
    wrong[16..20].copy_from_slice(&1e30f32.to_le_bytes());
    assert!(GroundGrid::read(&wrong).is_ok_and(|grid| grid.range().1 <= 9_500.0));
}

#[test]
fn every_camera_stays_over_its_ground() {
    let mut map = canyon();
    let points = vec![
        near(&map, -28.0, -25.0),
        near(&map, 0.0, 10.0),
        near(&map, 28.0, 28.0),
    ];
    map.route = Some(MapRoute {
        points,
        from: None,
        to: None,
    });
    let half = SCENE_UNITS * GROUND_SHARE / 2.0;
    for (width, height, high) in [(5, 1, 3_000.0), (60, 2, 2_500.0), (1_500, 10, 8_000.0)] {
        map.width_km = width;
        map.height = height;
        // The route of a map of another size is no matter here.
        if width == 5 {
            let to = near(&map, 2.0, 2.0);
            map.route.as_mut().unwrap().points = vec![map.centre.at, to];
        }
        let grid = hills(high);
        for camera in MapCamera::ALL {
            map.camera = camera;
            for size in [VERTICAL, WIDE, (1080, 1080)] {
                let path = CameraPath::of(&map, &grid, size, 40);
                assert_eq!(path.poses().len(), 40);
                for pose in path.poses() {
                    assert!(pose.at[0].abs() < half && pose.at[1].abs() < half);
                    // Every edge of the ground is out of the frame.
                    for step in 0..=20 {
                        let along = half * (f64::from(step) / 10.0 - 1.0);
                        for edge in [
                            [along, half, 0.0],
                            [along, -half, 0.0],
                            [half, along, 0.0],
                            [-half, along, 0.0],
                        ] {
                            let seen = pose.sees(edge, size);
                            let inside = |at: f64| (0.001..=0.999).contains(&at);
                            assert!(
                                seen.is_none_or(|(x, y)| !inside(x) || !inside(y)),
                                "{camera:?} {width} km {size:?} {pose:?} {seen:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_centre_is_in_the_middle_and_north_is_up() {
    let map = canyon();
    let grid = hills(0.0);
    let path = CameraPath::of(&map, &grid, WIDE, 10);
    let last = path.poses().last().unwrap();
    let (x, y) = last
        .sees(scene_place(&map, &grid, map.centre.at), WIDE)
        .unwrap();
    assert!((x - 0.5).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
    let north = scene_place(&map, &grid, near(&map, 0.0, 5.0));
    assert!(last.sees(north, WIDE).unwrap().1 < 0.5);
    let east = scene_place(&map, &grid, near(&map, 5.0, 0.0));
    assert!(last.sees(east, WIDE).unwrap().0 > 0.5);
}

#[test]
fn a_map_credits_whose_ground_it_shows() {
    let of = |said: &[Option<&str>]| Survey::of_tiles(said.iter().copied());
    assert_eq!(
        of(&[Some("srtm/N36W113.tif, gmted/a.tif"), Some("etopo1/b.tif")]),
        [Survey::Usgs, Survey::Etopo1]
    );
    // A name nobody knows, a tile that says nothing, no tile: everyone.
    assert_eq!(of(&[Some("srtm/a.tif,moon/b.tif")]).len(), 11);
    assert_eq!(of(&[Some("srtm/a.tif"), None]).len(), 11);
    assert_eq!(of(&[]).len(), 11);
    let long = "srtm/N36W113.tif,".repeat(200);
    assert_eq!(of(&[Some(&long)]).len(), 11);
    for survey in Survey::ALL {
        assert_eq!(Survey::from_codes(&[survey.code().to_owned()]), [survey]);
    }
    assert_eq!(Survey::from_codes(&["moon".to_owned()]).len(), 11);
}

#[test]
fn a_changed_word_is_noticed() {
    let words = |text: &str| {
        let word = |word: &str| SceneWord {
            word: word.into(),
            start: Duration::ZERO,
        };
        SceneWords::new(text.split(' ').map(word).collect())
    };
    let mut map = canyon();
    map.water = Some(MapRise {
        metres: 60,
        shown: true,
        from: Cue::on(&words("the sea rose"), 1),
        to: None,
        entry: None,
    });
    assert!(map.holds_words(&words("the sea rises")));
    assert!(!map.holds_words(&words("the water rises")));
    assert_eq!(map.value_names(), [None]);
    map.change_cues(|_| None);
    assert_eq!(map.cues().count(), 0);
}

#[test]
fn a_place_the_camera_never_shows_is_told() {
    let mut map = canyon();
    let ground = hills(1_800.0);
    let middle = map.centre.at;
    let (east, north) = (near(&map, 28.0, 0.0), near(&map, 0.0, 28.0));
    map.names = vec![name("Here", middle), name("East", east)];
    map.route = Some(MapRoute {
        points: vec![middle, north],
        from: None,
        to: None,
    });
    // An upright frame leaves the east out, and a wide one the north.
    let none = SceneWords::default();
    let unseen = |size| unseen_places(&map, &ground, size, 90, &none);
    assert_eq!(unseen(VERTICAL).names, [east]);
    assert_eq!(unseen(WIDE).route, [north]);
    for size in [VERTICAL, WIDE] {
        assert!(!unseen(size).names.contains(&middle));
        assert!(!unseen(size).route.contains(&middle));
    }
}

/// The camera comes closer: what it leaves behind is seen only by what is
/// due early.
#[test]
fn a_place_the_camera_left_before_it_was_due_is_told() {
    let ground = hills(1_800.0);
    let words = SceneWords::new(
        (["soon", "then"].into_iter().zip([700, 4_500]))
            .map(|(word, at)| SceneWord {
                word: word.into(),
                start: Duration::from_millis(at),
            })
            .collect(),
    );
    let mut map = canyon();
    let path = CameraPath::of(&map, &ground, WIDE, 150);
    let inside = |at: GeoPoint, frame: usize| {
        let place = scene_place(&map, &ground, at);
        (path.poses()[frame].sees(place, WIDE))
            .is_some_and(|(x, y)| (0.02..=0.98).contains(&x) && (0.02..=0.98).contains(&y))
    };
    let left = (0..30)
        .map(|north| near(&map, 0.0, f64::from(north)))
        .find(|at| inside(*at, 45) && !inside(*at, 130))
        .expect("a place it leaves behind");
    for (word, at, told) in [("soon", 0, false), ("then", 1, true)] {
        let cue = Some(Cue {
            at,
            word: word.into(),
        });
        map.names = vec![MapName {
            cue: cue.clone(),
            ..name("Left", left)
        }];
        // The line gets to its last point on the same word.
        map.route = Some(MapRoute {
            points: vec![map.centre.at, left],
            from: None,
            to: cue,
        });
        let unseen = unseen_places(&map, &ground, WIDE, 150, &words);
        assert_eq!(unseen.names.contains(&left), told, "{word}");
        assert_eq!(unseen.route.contains(&left), told, "{word}");
    }
}
