use std::time::Duration;

use super::*;
use crate::{
    BasisKind, DeclarationDraft, DeclarationError, GeoPoint, GroundGrid, MapCamera, MapCentre,
    MapName, MapRise, MapRoute, SceneWord, fold_word,
};

fn words(text: &str, step: u64) -> SceneWords {
    let words = text.split_whitespace().enumerate();
    SceneWords::new(
        words
            .map(|(at, word)| SceneWord {
                word: fold_word(word),
                start: Duration::from_millis(at as u64 * step),
            })
            .collect(),
    )
}

struct Look {
    words: SceneWords,
    graphics: Graphics,
    aspect: AspectRatio,
    length: Duration,
}

impl Look {
    fn new() -> Self {
        Self {
            words: words("the river cut the canyon deep", 400),
            graphics: Graphics::default(),
            aspect: AspectRatio::Vertical,
            length: Duration::from_secs(5),
        }
    }

    fn wants(&self) -> ThreeDWants<'_> {
        ThreeDWants {
            words: &self.words,
            graphics: &self.graphics,
            aspect: self.aspect,
            length: self.length,
        }
    }
}

fn centre() -> GeoPoint {
    GeoPoint::new(36.1, -112.1).unwrap()
}

/// A map with a name on *river* and a route from *cut* to *deep*.
fn map(words: &SceneWords) -> ReliefMap {
    let mut map = ReliefMap::around(
        MapCentre {
            name: None,
            at: centre(),
        },
        60,
    );
    map.names = vec![MapName {
        text: "North Rim".into(),
        at: centre(),
        cue: Cue::on(words, 1),
        entry: None,
    }];
    map.route = Some(MapRoute {
        points: vec![centre(), GeoPoint::new(36.2, -112.0).unwrap()],
        from: Cue::on(words, 2),
        to: Cue::on(words, 5),
    });
    map
}

fn ground(map: &ReliefMap) -> Ground {
    Ground {
        file: "ground.bin".into(),
        area: GroundArea::of(map),
        surveys: vec!["usgs".into()],
    }
}

fn set_up(look: &Look) -> ThreeDScene {
    let mut scene = ThreeDScene::new(Make::Map, SceneKind::Drawn);
    let map = map(&look.words);
    scene.set_ground(ground(&map));
    scene.set_map(map);
    scene
}

fn plate(scene: &ThreeDScene, look: &Look, finish: DrawFinish) -> DrawnPlate {
    DrawnPlate {
        file: "plate.mp4".into(),
        of: PlateOf::Map {
            map: Box::new(scene.map().unwrap().clone()),
            ground: scene.ground().unwrap().clone(),
        },
        finish,
        size: (108, 192),
        frames: drawn_frames(look.length),
        blender: "5.2.6".into(),
        device: "OPTIX".into(),
        frame: Some(Duration::from_secs(2)),
        made: None,
    }
}

fn drawn(look: &Look) -> ThreeDScene {
    let mut scene = set_up(look);
    let ask = scene.plate_ask(&look.wants()).unwrap();
    scene.add_plate(ask, plate(&scene, look, DrawFinish::Full));
    let ask = scene.names_ask(&look.wants()).unwrap();
    assert!(scene.add_names(ask, "named.mp4".into()));
    scene
}

const READY: ThreeDState = ThreeDState::Ready { quick: false };

#[test]
fn a_map_goes_from_set_up_to_ready() {
    let look = Look::new();
    let mut scene = ThreeDScene::new(Make::Map, SceneKind::Drawn);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToSetUp);
    scene.set_map(map(&look.words));
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToSetUp);
    assert_eq!(scene.plate_ask(&look.wants()), None);
    scene.set_ground(ground(scene.map().unwrap()));
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    let ask = scene.plate_ask(&look.wants()).unwrap();
    scene.add_plate(ask, plate(&scene, &look, DrawFinish::Quick));
    // The new frames play at once, and their names are written after.
    assert_eq!(scene.clip().unwrap().file, "plate.mp4");
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToName);
    let ask = scene.names_ask(&look.wants()).unwrap();
    assert!(scene.add_names(ask, "named.mp4".into()));
    assert_eq!(
        scene.state(&look.wants()),
        ThreeDState::Ready { quick: true }
    );
    let files: Vec<&str> = scene.files().collect();
    assert_eq!(files, ["ground.bin", "named.mp4", "plate.mp4"]);
}

#[test]
fn a_name_draws_nothing_again() {
    let mut look = Look::new();
    let scene = drawn(&look);
    assert_eq!(scene.state(&look.wants()), READY);
    let changed = |change: &dyn Fn(&mut MapName)| {
        let mut scene = scene.clone();
        let mut map = scene.map().unwrap().clone();
        change(&mut map.names[0]);
        scene.set_map(map);
        scene.state(&look.wants())
    };
    assert_eq!(
        changed(&|name| name.text = "Rim".into()),
        ThreeDState::ToName
    );
    assert_eq!(
        changed(&|name| name.at = GeoPoint::new(36.15, -112.1).unwrap()),
        ThreeDState::ToName
    );
    assert_eq!(
        changed(&|name| name.cue = Cue::on(&look.words, 4)),
        ThreeDState::ToName
    );
    // Another typeface.
    look.graphics.type_pair = crate::TypePair::ALL
        .into_iter()
        .find(|pair| *pair != look.graphics.type_pair)
        .unwrap();
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToName);
    // With every name gone, the plate is the clip.
    let mut bare = scene.clone();
    let mut map = bare.map().unwrap().clone();
    map.names.clear();
    bare.set_map(map);
    assert!(bare.plate_is_the_clip(&look.wants()));
    assert_eq!(bare.clip().unwrap().file, "plate.mp4");
    assert_eq!(bare.state(&look.wants()), READY);
}

#[test]
fn what_blender_draws_asks_to_be_drawn_again() {
    let mut look = Look::new();
    let scene = drawn(&look);
    let mut higher = scene.clone();
    let mut map = higher.map().unwrap().clone();
    let before = map.clone();
    map.height = 7;
    higher.set_map(map);
    assert_eq!(higher.state(&look.wants()), ThreeDState::ToDraw);
    // Set back, its clip is taken up again; kept, it is taken as it is.
    let mut back = higher.clone();
    back.set_map(before);
    assert_eq!(back.state(&look.wants()), READY);
    assert!(higher.keep_clip(&look.wants()));
    assert_eq!(higher.state(&look.wants()), READY);
    // Another place has no ground yet, but its clip can be kept.
    let mut other = scene.clone();
    let mut map = other.map().unwrap().clone();
    map.width_km = 90;
    other.set_map(map);
    assert_eq!(other.state(&look.wants()), ThreeDState::ToSetUp);
    assert!(other.keep_clip(&look.wants()));
    assert_eq!(other.state(&look.wants()), READY);
    // The channel's colours count only where they are shown.
    look.graphics.colours.accent = crate::Rgb(1, 2, 3);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToName);
    look.aspect = AspectRatio::Landscape;
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
}

#[test]
fn a_narration_that_moved_a_little_keeps_the_clip() {
    let mut look = Look::new();
    let scene = drawn(&look);
    // The fifth word 200 ms later.
    look.words = words("the river cut the canyon deep", 440);
    look.length = Duration::from_millis(5_400);
    assert_eq!(scene.state(&look.wants()), READY);
    look.words = words("the river cut the canyon deep", 441);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    look.words = words("the river cut the canyon deep", 400);
    look.length = Duration::from_millis(5_501);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    look.length = Duration::from_millis(3_999);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
}

#[test]
fn a_changed_word_moves_nothing_by_itself() {
    let mut look = Look::new();
    let mut scene = drawn(&look);
    look.words = words("the stream cut the canyon deep", 400);
    assert_eq!(scene.state(&look.wants()), ThreeDState::WordsChanged);
    assert_eq!(scene.plate_ask(&look.wants()), None);
    assert_eq!(scene.names_ask(&look.wants()), None);
    let mut kept = scene.clone();
    assert!(kept.keep_clip(&look.wants()));
    assert_eq!(kept.state(&look.wants()), READY);
    scene.use_words_now(&look.words);
    assert_eq!(scene.state(&look.wants()), READY);
    // A narration with no words leaves nothing to wait for.
    scene.use_words_now(&SceneWords::default());
    assert_eq!(scene.map().unwrap().cues().count(), 0);
}

#[test]
fn a_drawing_is_taken_in_as_what_it_was_asked_for() {
    let look = Look::new();
    let mut scene = set_up(&look);
    let ask = scene.plate_ask(&look.wants()).unwrap();
    let made = plate(&scene, &look, DrawFinish::Full);
    let mut map = scene.map().unwrap().clone();
    map.camera = MapCamera::Orbit;
    scene.set_map(map);
    scene.add_plate(ask.clone(), made);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    // So is a failure: what was changed since is tried afresh.
    scene.failed(ask, NotDrawnWhy::Scene, "no memory".into());
    assert_eq!(scene.not_drawn(&look.wants()), None);
}

#[test]
fn a_version_keeps_what_still_fits() {
    let look = Look::new();
    let scene = drawn(&look).for_a_version(&HashMap::new(), true);
    assert!(scene.is_in_source_language());
    assert_eq!(
        scene.clone().moved(6, &look.words).state(&look.wants()),
        READY
    );
    let other = words("o rio cortou fundo", 500);
    let moved = scene.moved(6, &other);
    let mut look = look;
    look.words = other;
    assert_eq!(moved.state(&look.wants()), ThreeDState::WordsChanged);
    // Its form saved is the user having looked.
    let mut looked = moved.clone();
    let mut map = looked.map().unwrap().clone();
    map.names[0].text = "Borda Norte".into();
    looked.set_map(map);
    assert!(!looked.is_in_source_language());
    assert_eq!(looked.state(&look.wants()), ThreeDState::ToDraw);
}

#[test]
fn a_record_is_read_whole_or_kept_to_the_byte() {
    let look = Look::new();
    let scene = drawn(&look);
    let text = scene.to_json();
    assert_eq!(
        StoredThreeDScene::read(text.clone()),
        StoredThreeDScene::of(scene)
    );
    for newer in [
        text.replacen("\"format\":1", "\"format\":2", 1),
        text.replacen("\"make\":\"map\"", "\"make\":\"sculpted\"", 1),
        text.replace("\"width_km\":60", "\"width_km\":2000"),
        text.replacen('{', "{\"script\":\"import os\",", 1),
    ] {
        let read = StoredThreeDScene::read(newer.clone());
        assert_eq!(read.scene(), None, "{newer}");
        assert_eq!(read.clip().unwrap().file, "named.mp4");
        assert_eq!(read.text(), newer);
        assert!(read.files().any(|file| file == "ground.bin"));
    }
    let outside = StoredThreeDScene::read(text.replace("named.mp4", "../secret.mp4"));
    assert_eq!(outside.clip(), None);
    assert!(outside.files().all(|file| !file.contains("..")));
}

fn draft(basis: BasisKind) -> DeclarationDraft {
    DeclarationDraft {
        basis,
        detail: "Smithsonian".into(),
        credit_line: "Camera, Smithsonian".into(),
        notice: String::new(),
        confirmed: true,
    }
}

fn camera_model() -> ModelShot {
    let mut shot = ModelShot::new(ImportedModel {
        file: "camera.glb".into(),
        name: "camera.glb".into(),
        format: ModelFormat::Glb,
        digest: "ab".into(),
        declaration: ModelDeclaration::new(&draft(BasisKind::Permission), 1).unwrap(),
    });
    shot.names = vec![ModelLabel {
        text: "Lens".into(),
        at: [0, -900, 0],
        cue: None,
        entry: None,
    }];
    shot
}

fn facts() -> ModelFacts {
    ModelFacts {
        triangles: 1_200,
        size_mm: [120, 90, 80],
        distance: 4_000,
    }
}

#[test]
fn a_3d_model_is_set_up_once_it_was_looked_at() {
    let look = Look::new();
    let mut scene = ThreeDScene::new(Make::Model, SceneKind::Drawn);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToSetUp);
    let shot = camera_model();
    scene.set_model(shot.clone());
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToSetUp);
    let seen = ModelLook {
        file: "look.png".into(),
        hits: "look.json".into(),
        of: shot.looks(),
        facts: facts(),
    };
    assert!(!scene.set_model_look("cd", seen.clone()));
    assert!(scene.set_model_look("ab", seen));
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    let ask = scene.plate_ask(&look.wants()).unwrap();
    let of = PlateOf::Model {
        shot: Box::new(scene.model().unwrap().clone()),
        facts: facts(),
    };
    let made = DrawnPlate {
        of,
        ..plate(&set_up(&look), &look, DrawFinish::Full)
    };
    scene.add_plate(ask, made);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToName);
    let Some(ThreeDCredit::Model(declared)) = scene.credits_of("plate.mp4") else {
        panic!("a 3D model is credited");
    };
    assert_eq!(declared.credit_line, "Camera, Smithsonian");
    assert_eq!(scene.credits_of("camera.glb"), None);

    // The name is over the front while it faces the camera.
    let track = &name_tracks(&scene, None, &look.wants()).unwrap()[0];
    let points = track.points.as_ref().unwrap();
    assert_eq!(points.len() as u32, drawn_frames(look.length));
    assert!(points[0].2 > 0.9, "{:?}", points[0]);
    // Turned a third of the way round and more, it goes.
    assert!(points[130].2 < 0.1, "{:?}", points[130]);
    // What it names is within what the model takes of the frame.
    let [left, top, right, bottom] = track.around.unwrap();
    assert!(left < right && top < bottom);
    assert!((points.iter()).all(|(x, y, seen)| {
        *seen == 0.0 || ((left..=right).contains(x) && (top..=bottom).contains(y))
    }));
}

#[test]
fn a_3d_model_is_declared_as_every_import() {
    let refused = |change: &dyn Fn(&mut DeclarationDraft)| {
        let mut draft = draft(BasisKind::Permission);
        change(&mut draft);
        ModelDeclaration::new(&draft, 1).unwrap_err()
    };
    assert_eq!(
        refused(&|draft| draft.confirmed = false),
        DeclarationError::NotConfirmed
    );
    assert_eq!(
        refused(&|draft| draft.credit_line.clear()),
        DeclarationError::CreditLine
    );
    let own = ModelDeclaration::new(&draft(BasisKind::MyOwn), 1).unwrap();
    assert!(own.basis().is_my_own());
}

#[test]
fn a_click_on_the_picture_finds_the_model() {
    let mut hits = vec![None; 12];
    hits[5] = Some([10, 20, 30]);
    let grid = HitGrid::new(4, 3, hits).unwrap();
    assert_eq!(HitGrid::read(&grid.to_json()), Ok(grid.clone()));
    // A place goes back to where the picture shows it; one behind does not.
    let hit = grid.at(0.5, 0.5).unwrap();
    let (x, y) = grid.place_of(hit).unwrap();
    assert_eq!(grid.at(x, y), Some(hit));
    assert_eq!(grid.place_of([-1_000, -1_000, -1_000]), None);
    assert_eq!(grid.at(0.3, 0.5), Some([10, 20, 30]));
    assert_eq!(grid.at(0.0, 0.0), Some([10, 20, 30]));
    assert_eq!(HitGrid::new(4, 3, vec![Some([1_001, 0, 0]); 12]), None);
    assert!(HitGrid::read("{\"columns\":9,\"rows\":9,\"hits\":[]}").is_err());
}

#[test]
fn names_of_a_map_point_where_they_are() {
    let look = Look::new();
    let mut scene = drawn(&look);
    let mut map = scene.map().unwrap().clone();
    map.water = Some(MapRise {
        metres: 60,
        shown: true,
        from: Cue::on(&look.words, 3),
        to: None,
        entry: None,
    });
    scene.set_map(map);
    let ground = GroundGrid::new(3, vec![800.0; 9], vec![false; 9], 0.0).unwrap();
    let tracks = name_tracks(&scene, Some(&ground), &look.wants()).unwrap();
    let frames = drawn_frames(look.length) as usize;
    let (name, rise) = (&tracks[0], &tracks[1]);
    assert_eq!(name.enters, Duration::from_millis(400));
    let points = name.points.as_ref().unwrap();
    assert_eq!(points.len(), frames);
    // The centre stays in the middle of the frame, whole.
    assert!(
        points
            .iter()
            .all(|(x, y, seen)| (x - 0.5).abs() < 0.01 && (y - 0.5).abs() < 0.01 && *seen == 1.0)
    );
    assert_eq!((rise.text.as_str(), &rise.points), ("+60 m", &None));
    assert_eq!(rise.enters, Duration::from_millis(1_200));
}

/// A plan of `count` scenes of real narration, each asked to show a map
/// where `mapped` says so.
fn planned(count: usize, mapped: &[usize], maps: bool, ad: bool) -> crate::ScenePlan {
    let text = (0..count)
        .map(|at| format!("Sentence number {at} here."))
        .collect::<Vec<_>>()
        .join(" ");
    let narration = crate::scene::tests::narration(&text, 0);
    let scenes = (0..count)
        .map(|at| crate::SceneDraft {
            first_sentence: at,
            prompt: "a canyon".into(),
            map: mapped.contains(&at).then(|| crate::PlannedMap {
                centre: "Grand Canyon".into(),
                width_km: 60,
                subject: "Where the canyon is".into(),
                found: Some(MapCentre {
                    name: Some("Grand Canyon".into()),
                    at: centre(),
                }),
                ..crate::PlannedMap::default()
            }),
            ..crate::SceneDraft::default()
        })
        .collect();
    let draft = crate::PlanDraft {
        scenes,
        maps,
        product: ad.then(crate::ProductPictures::default),
        ..crate::PlanDraft::default()
    };
    crate::ScenePlan::from_draft(
        crate::timeline::tests::generation(),
        &narration,
        draft,
        std::time::SystemTime::UNIX_EPOCH,
    )
    .unwrap()
}

fn in_three_d(plan: &crate::ScenePlan) -> Vec<usize> {
    let scenes = plan.scenes().iter().enumerate();
    scenes
        .filter(|(_, scene)| scene.is_three_d_scene())
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn a_plan_proposes_few_maps_and_never_two_in_a_row() {
    assert_eq!(in_three_d(&planned(10, &[2, 3, 6, 8], true, false)), [2, 6]);
    assert_eq!(in_three_d(&planned(3, &[0, 2], true, false)), [0]);
    assert!(in_three_d(&planned(10, &[2, 6], false, false)).is_empty());
    assert!(in_three_d(&planned(10, &[2, 6], true, true)).is_empty());
    let plan = planned(5, &[1], true, false);
    let scene = plan.scenes()[1].three_d_scene().unwrap();
    assert!(scene.is_only_proposed());
    assert_eq!(scene.subject(), Some("Where the canyon is"));
    assert_eq!(scene.ground(), None);
    assert_eq!(plan.three_d_by_hand(), 0);
}

#[test]
fn a_3d_scene_is_the_users_own_drawing_and_goes_back_to_what_it_was() {
    let look = Look::new();
    let mut plan = planned(5, &[], true, false);
    let now = std::time::SystemTime::UNIX_EPOCH;
    let made = drawn(&look);
    assert!(
        plan.change_three_d(1, Make::Map, |scene| *scene = made.clone(), now)
            .unwrap()
    );
    let scene = &plan.scenes()[1];
    assert!(scene.is_undrawn() && scene.is_only_a_clip());
    assert_eq!(scene.own_clip(), Some("named.mp4"));
    assert_eq!(scene.picture(), None);
    assert!(scene.standing_frame().is_some());
    // No file of it may reach a model.
    for file in ["named.mp4", "plate.mp4", "ground.bin"] {
        assert!(plan.drawn_by_bardo(file), "{file}");
    }
    let shown = crate::ThreeDShown::of_plan(&plan);
    assert_eq!(shown[0].surveys, [Survey::Usgs]);
    let credits = crate::RenderAttribution::of_video(
        &["named.mp4".into()],
        &[],
        &crate::MediaRights::default(),
        &shown,
        false,
    );
    let block = credits.block(ContentLanguage::Portuguese);
    assert!(
        block.contains("courtesy of the U.S. Geological Survey"),
        "{block}"
    );
    assert!(plan.leave_three_d(1, now).unwrap());
    assert_eq!(plan.scenes()[1].kind(), SceneKind::Drawn);
    // What it had is there again.
    assert!(plan.change_three_d(1, Make::Model, |_| {}, now).unwrap());
    assert_eq!(plan.scenes()[1].three_d_scene().unwrap().make(), Make::Map);
}
