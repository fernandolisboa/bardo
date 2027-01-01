//! Written scenes (#736).

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, SystemTime};

use super::*;
use crate::{
    Attempt, AttemptFrame, ChangeNote, ChangeOf, JobId, PageVersion, SceneSubject, SceneWord,
    SlotMap, fold_word,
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
            words: words("two gears hold each other", 400),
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

    /// A script that waits for the words numbered `used`.
    fn script(&self, text: &str, used: &[u32]) -> PageVersion {
        PageVersion {
            page: text.to_owned(),
            contract: SCRIPT_CONTRACT,
            shape: self.aspect.code().to_owned(),
            faces: String::new(),
            language: String::new(),
            slots: SlotMap::offered(&self.words, None)
                .of_page(&used.iter().copied().collect::<BTreeSet<_>>()),
            numbers: Vec::new(),
            writer: None,
            checker: None,
            corrections: 0,
            findings: Vec::new(),
            note: None,
            clip: None,
            not_filmed: None,
            made: Some(WritingMade::new(JobId::new(), SystemTime::UNIX_EPOCH)),
            frames: vec![AttemptFrame {
                file: format!("{text}.jpg"),
                at_ms: 500,
            }],
            from_outside: false,
        }
    }
}

fn subject() -> SceneSubject {
    SceneSubject::new("Two gears turning against each other").unwrap()
}

fn to_write() -> ThreeDScene {
    let mut scene = ThreeDScene::new(Make::Written, SceneKind::Drawn);
    scene.set_written_subject(&subject());
    scene
}

fn written(look: &Look, text: &str, used: &[u32]) -> ThreeDScene {
    let mut scene = to_write();
    write(&mut scene, look.script(text, used));
    scene
}

fn write(scene: &mut ThreeDScene, script: PageVersion) {
    let written = scene.written_mut().unwrap();
    written.write();
    written.came_right(script);
}

fn change(scene: &mut ThreeDScene, script: PageVersion) {
    let written = scene.written_mut().unwrap();
    let note = ChangeNote::new("Slower").unwrap();
    written.change(ChangeOf::InUse, &note).unwrap();
    written.came_right(script);
}

/// Draws what the scene wants now into `file`.
fn draw(scene: &mut ThreeDScene, look: &Look, file: &str) {
    let ask = scene.plate_ask(&look.wants()).expect("it can be drawn");
    let plate = DrawnPlate {
        file: file.to_owned(),
        of: PlateOf::Written {
            script: scene.script().unwrap().page.clone(),
        },
        finish: DrawFinish::Full,
        size: (1080, 1920),
        frames: ask.frames(),
        blender: "5.2.6".into(),
        device: "CPU".into(),
        frame: None,
        made: None,
    };
    scene.add_plate(ask, plate);
}

fn files(scene: &ThreeDScene) -> Vec<&str> {
    scene.files().collect()
}

const READY: ThreeDState = ThreeDState::Ready { quick: false };

#[test]
fn an_accepted_script_waits_for_the_user_to_draw_it() {
    let look = Look::new();
    let mut scene = ThreeDScene::new(Make::Written, SceneKind::Drawn);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToSetUp);
    scene.set_written_subject(&subject());
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToWrite);
    scene.written_mut().unwrap().write();
    let stopped = ThreeDState::Stopped { has_script: false };
    assert_eq!(scene.state(&look.wants()), stopped);
    assert!(stopped.holds(), "there is nothing to play");
    let script = look.script("gears", &[1]);
    scene.written_mut().unwrap().came_right(script);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    assert_eq!(files(&scene), ["gears.jpg"], "its preview until then");
    draw(&mut scene, &look, "one.mp4");
    assert_eq!(scene.state(&look.wants()), READY);
    assert_eq!(scene.shown_make(), Some(Make::Written));
    assert_eq!(scene.clip().unwrap().file, "one.mp4");
}

#[test]
fn a_scripts_words_are_timed_by_their_own_numbers() {
    let look = Look::new();
    let scene = written(&look, "gears", &[1, 3]);
    let ask = scene.plate_ask(&look.wants()).unwrap();
    let cues = scene.written().unwrap().cues(&ask);
    assert_eq!(cues, [(1, 0.4), (3, 1.2)]);
}

#[test]
fn a_clip_stays_while_its_words_move_a_little() {
    let mut look = Look::new();
    let mut scene = written(&look, "gears", &[1]);
    draw(&mut scene, &look, "one.mp4");
    look.words = words("two gears hold each other", 550);
    assert_eq!(scene.state(&look.wants()), READY, "0.15 s later");
    look.words = words("two gears hold each other", 700);
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    assert!(scene.keep_clip(&look.wants()));
    assert_eq!(scene.state(&look.wants()), READY);
    look.words = words("two wheels hold each other", 700);
    assert_eq!(scene.state(&look.wants()), ThreeDState::WordsChanged);
    assert!(scene.plate_ask(&look.wants()).is_none());
    scene.use_words_now(&look.words);
    assert_eq!(scene.state(&look.wants()), READY);
}

#[test]
fn a_written_scene_keeps_its_own_shape_and_reads_colours_only_if_it_says_so() {
    let mut look = Look::new();
    let mut plain = written(&look, "gears", &[]);
    let mut coloured = written(&look, "gears in COLOURS['accent']", &[]);
    draw(&mut plain, &look, "one.mp4");
    draw(&mut coloured, &look, "two.mp4");
    look.aspect = AspectRatio::Landscape;
    assert_eq!(plain.state(&look.wants()), READY, "it plays with bars");
    look.graphics.colours.accent = look.graphics.colours.ground;
    assert_eq!(plain.state(&look.wants()), READY);
    assert_eq!(coloured.state(&look.wants()), ThreeDState::ToDraw);
}

#[test]
fn a_later_script_waits_while_the_one_in_use_plays() {
    let look = Look::new();
    let mut scene = written(&look, "one", &[]);
    draw(&mut scene, &look, "one.mp4");
    change(&mut scene, look.script("two", &[]));
    assert_eq!(scene.state(&look.wants()), ThreeDState::Review);
    assert!(!ThreeDState::Review.holds());
    assert_eq!(files(&scene), ["one.jpg", "one.mp4", "two.jpg"]);

    let mut kept = scene.clone();
    assert!(kept.written_mut().unwrap().keep_current());
    assert_eq!(kept.state(&look.wants()), READY);
    assert_eq!(files(&kept), ["one.jpg", "one.mp4"]);

    assert!(scene.use_new_script());
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    assert_eq!(scene.clip().unwrap().file, "one.mp4", "still to look at");
    assert!(scene.written().unwrap().replaced().is_some());
    assert!(scene.plays_another_script(), "that clip is the former's");

    let mut back = scene.clone();
    assert!(back.go_back());
    assert_eq!(back.script().unwrap().page, "one");
    assert_eq!(
        back.state(&look.wants()),
        ThreeDState::Review,
        "with its clip"
    );
    assert!(!back.plays_another_script());
    assert!(!back.go_back(), "once");

    draw(&mut scene, &look, "two.mp4");
    assert_eq!(scene.state(&look.wants()), READY);
    assert!(!scene.go_back(), "the new clip is drawn");
    assert_eq!(files(&scene), ["two.jpg", "two.mp4"]);
    assert!(!scene.plays_another_script());
}

#[test]
fn going_back_returns_to_the_script_whose_clip_is_there() {
    let look = Look::new();
    let mut scene = written(&look, "one", &[]);
    draw(&mut scene, &look, "one.mp4");
    for text in ["two", "three"] {
        change(&mut scene, look.script(text, &[]));
        assert!(scene.use_new_script());
    }
    // With another in review, one of the two would have to go.
    let mut third = scene.clone();
    change(&mut third, look.script("four", &[]));
    assert!(!third.goes_back() && !third.go_back());
    assert_eq!(third.script().unwrap().page, "three");
    assert!(scene.go_back());
    assert_eq!(scene.script().unwrap().page, "one");
    assert_eq!(scene.state(&look.wants()), ThreeDState::Review);
}

#[test]
fn a_first_writing_that_failed_goes_back_to_what_was_there() {
    let look = Look::new();
    let mut scene = to_write();
    scene.written_mut().unwrap().write();
    let attempt = Attempt {
        page: Some(Box::new(PageVersion {
            frames: Vec::new(),
            ..look.script("wrong", &[])
        })),
        frames: look.script("wrong", &[]).frames,
        ..Attempt::default()
    };
    assert!(!scene.came_wrong(attempt.clone()), "no make before it");
    assert!(scene.use_attempt_script());
    assert_eq!(scene.state(&look.wants()), ThreeDState::ToDraw);
    assert_eq!(files(&scene), ["wrong.jpg"], "the preview it is drawn by");

    let centre = crate::MapCentre {
        name: None,
        at: crate::GeoPoint::new(36.1, -112.1).unwrap(),
    };
    let mut scene = ThreeDScene::new(Make::Map, SceneKind::Drawn);
    scene.set_map(ReliefMap::around(centre, 60));
    scene.set_make(Make::Written);
    scene.set_written_subject(&subject());
    scene.written_mut().unwrap().write();
    assert!(scene.came_wrong(attempt.clone()));
    assert_eq!(scene.make(), Make::Map, "the map is there still");
    assert!(scene.written().unwrap().record().attempt().is_some());

    let mut scene = written(&look, "right", &[]);
    let note = ChangeNote::new("Faster").unwrap();
    let kept = scene.written_mut().unwrap();
    kept.change(ChangeOf::InUse, &note).unwrap();
    assert!(scene.came_wrong(attempt));
    assert_eq!(scene.make(), Make::Written, "a change loses nothing");
}

#[test]
fn a_stopped_change_holds_nothing_and_can_be_discarded() {
    let look = Look::new();
    let mut scene = written(&look, "one", &[]);
    draw(&mut scene, &look, "one.mp4");
    let note = ChangeNote::new("Faster").unwrap();
    let kept = scene.written_mut().unwrap();
    kept.change(ChangeOf::InUse, &note).unwrap();
    let stopped = ThreeDState::Stopped { has_script: true };
    assert_eq!(scene.state(&look.wants()), stopped);
    assert!(!stopped.holds());
    assert_eq!(scene.discard_writing(), Some(true));
    assert_eq!(scene.discard_writing(), None);
    assert_eq!(scene.state(&look.wants()), READY);
}

#[test]
fn a_script_from_outside_runs_only_when_the_user_draws_it() {
    let look = Look::new();
    let mut scene = written(&look, "one", &[]);
    change(&mut scene, look.script("two", &[]));
    let kept = scene.written_mut().unwrap();
    let note = ChangeNote::new("Faster").unwrap();
    kept.change(ChangeOf::InUse, &note).unwrap();

    let mut scene = scene.from_outside();
    let record = scene.written().unwrap().record();
    assert!(record.writing().is_none(), "going on would run its script");
    assert!(scene.waits_for_the_users_draw());
    let kept = scene.written_mut().unwrap();
    for of in [ChangeOf::InUse, ChangeOf::Waiting] {
        assert!(kept.change(of, &note).is_none(), "a change draws its base");
    }
    kept.may_run();
    assert!(!scene.waits_for_the_users_draw());
    assert!(scene.use_new_script());
    assert!(scene.waits_for_the_users_draw(), "each script by itself");
    assert!(scene.go_back());
    assert!(!scene.waits_for_the_users_draw());

    let mut asked = to_write();
    asked.written_mut().unwrap().write();
    let asked = asked.from_outside();
    let record = asked.written().unwrap().record();
    assert!(record.writing().is_some(), "it holds no script yet");
}

#[test]
fn a_version_takes_the_script_in_use_and_its_clip() {
    let look = Look::new();
    let mut scene = written(&look, "one", &[1]);
    draw(&mut scene, &look, "one.mp4");
    change(&mut scene, look.script("two", &[]));
    let same = scene.clone().for_a_version(&HashMap::new(), true);
    let same = same.moved(look.words.len(), &look.words);
    assert_eq!(same.state(&look.wants()), READY, "it shows no words");
    assert_eq!(files(&same), ["one.jpg", "one.mp4"]);

    let mut other = Look::new();
    other.words = words("duas rodas que se encaixam", 400);
    let moved = scene.moved(look.words.len(), &other.words);
    assert_eq!(moved.state(&other.wants()), ThreeDState::WordsChanged);
}

#[test]
fn a_written_scene_is_stored_whole_or_kept_to_the_byte() {
    let look = Look::new();
    let mut scene = written(&look, "one", &[1]);
    draw(&mut scene, &look, "one.mp4");
    change(&mut scene, look.script("two", &[]));
    assert!(scene.use_new_script());
    let text = scene.to_json();
    let read = StoredThreeDScene::read(text.clone());
    assert_eq!(read.scene(), Some(&scene));

    let newer = text.replace("\"contract\":1", "\"contract\":2");
    let read = StoredThreeDScene::read(newer.clone());
    assert!(read.scene().is_none());
    assert_eq!(read.text(), newer);
    assert_eq!(read.clip().unwrap().file, "one.mp4");

    let elsewhere = text.replace("two.jpg", "../two.jpg");
    assert!(StoredThreeDScene::read(elsewhere).scene().is_none());
}
