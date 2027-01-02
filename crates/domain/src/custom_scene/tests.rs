use std::time::{Duration, SystemTime};

use super::*;
use crate::{FaultSource, Graphics, JobFailureKind, Rgb, SceneWord, StoredComposition, fold_word};

fn words(text: &str) -> SceneWords {
    SceneWords::new(
        text.split_whitespace()
            .enumerate()
            .map(|(at, word)| SceneWord {
                word: fold_word(word),
                start: Duration::from_millis(at as u64 * 400),
            })
            .collect(),
    )
}

fn subject() -> SceneSubject {
    SceneSubject::new("  Two tides, one on each side.  ").unwrap()
}

fn version(page: &str, words: &SceneWords, used: &[u32]) -> PageVersion {
    PageVersion {
        page: page.into(),
        contract: PAGE_CONTRACT,
        shape: "vertical".into(),
        faces: "poster".into(),
        language: "pt-BR".into(),
        slots: SlotMap::offered(words, None).of_page(&used.iter().copied().collect()),
        numbers: Vec::new(),
        writer: None,
        checker: None,
        corrections: 0,
        findings: Vec::new(),
        note: None,
        clip: None,
        not_filmed: None,
        made: None,
        frames: Vec::new(),
        from_outside: false,
    }
}

struct Look {
    words: SceneWords,
    colours: GraphicsColours,
    length: Duration,
}

impl Look {
    fn new(text: &str) -> Self {
        Self {
            words: words(text),
            colours: Graphics::default().colours,
            length: Duration::from_secs(5),
        }
    }

    fn wants(&self) -> PageWants<'_> {
        PageWants {
            words: &self.words,
            colours: &self.colours,
            length: self.length,
        }
    }

    fn clip(&self, version: &PageVersion, file: &str) -> FilmedClip {
        FilmedClip {
            file: file.into(),
            fingerprint: version.wanted_fingerprint(&self.wants()).unwrap(),
            length_ms: 5_000,
            browser: "Edge 143".into(),
        }
    }

    fn filmed(&self, page: &str, used: &[u32], file: &str) -> PageVersion {
        let mut version = version(page, &self.words, used);
        version.clip = Some(self.clip(&version, file));
        version
    }
}

#[test]
fn a_subject_and_a_note_say_something_within_their_limit() {
    assert_eq!(subject().as_str(), "Two tides, one on each side.");
    assert_eq!(SceneSubject::new(" \n"), Err(SubjectError::Empty));
    let long = "é".repeat(MAX_SUBJECT);
    assert!(SceneSubject::new(&long).is_ok());
    assert_eq!(
        SceneSubject::new(&format!("{long}a")),
        Err(SubjectError::TooLong(MAX_SUBJECT))
    );
    assert_eq!(ChangeNote::new(""), Err(SubjectError::Empty));
}

#[test]
fn the_first_version_is_used_and_every_later_one_waits() {
    let look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    assert_eq!(custom.state(&look.wants()), CustomState::ToWrite);
    assert!(!custom.was_paid());

    custom.write();
    assert_eq!(custom.state(&look.wants()), CustomState::Stopped);
    let (used, gone) = custom.came_right(look.filmed("one", &[1, 4], "one.mp4"));
    assert!(used && gone.is_empty());
    assert_eq!(custom.state(&look.wants()), CustomState::Ready);
    assert!(custom.was_paid());

    custom.write();
    let (used, gone) = custom.came_right(look.filmed("two", &[1], "two.mp4"));
    assert!(!used && gone.is_empty());
    assert_eq!(custom.state(&look.wants()), CustomState::Review);
    assert_eq!(custom.clip().unwrap().file, "one.mp4");

    // One more takes the place of the one that waited.
    let note = ChangeNote::new("a larger Moon").unwrap();
    assert_eq!(custom.change(ChangeOf::Waiting, &note), Some(()));
    let slots = custom.version(ChangeOf::Waiting).unwrap().slots.clone();
    assert_eq!(custom.base().unwrap().slots, slots);
    let (used, gone) = custom.came_right(look.filmed("three", &[1], "three.mp4"));
    assert!(!used);
    assert_eq!(gone, ["two.mp4"]);

    let mut kept = custom.clone();
    assert_eq!(kept.keep_current(), Some(vec!["three.mp4".to_owned()]));
    assert_eq!(kept.clip().unwrap().file, "one.mp4");
    assert_eq!(custom.use_waiting(), Some(vec!["one.mp4".to_owned()]));
    assert_eq!(custom.clip().unwrap().file, "three.mp4");
    assert_eq!(custom.use_waiting(), None);
}

#[test]
fn an_attempt_is_kept_and_used_only_when_asked() {
    let look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    custom.write();
    let attempt = |page: Option<PageVersion>| Attempt {
        page: page.map(Box::new),
        frames: vec![AttemptFrame {
            file: "frame-1.jpg".into(),
            at_ms: 500,
        }],
        faults: vec![CodeFault {
            source: FaultSource::Checked,
            text: "the Moon covers the title".into(),
        }],
        cannot: None,
        made: None,
    };
    custom.came_wrong(attempt(Some(version("last", &look.words, &[1]))));
    // Nothing of it is in the cut.
    assert_eq!(custom.clip(), None);
    assert!(!custom.has_page());
    assert_eq!(custom.files().collect::<Vec<_>>(), ["frame-1.jpg"]);

    let mut used = custom.clone();
    assert_eq!(used.use_attempt(), Some(vec!["frame-1.jpg".to_owned()]));
    assert_eq!(used.state(&look.wants()), CustomState::ToFilm);

    // A change of it always waits for review.
    let note = ChangeNote::new("a smaller Moon").unwrap();
    custom.change(ChangeOf::Attempt, &note).unwrap();
    let (in_use, gone) = custom.came_right(look.filmed("fixed", &[1], "fixed.mp4"));
    assert!(!in_use);
    assert_eq!(gone, ["frame-1.jpg"]);

    // One that was refused leaves only the reasons.
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    custom.write();
    custom.came_wrong(attempt(None));
    assert_eq!(custom.use_attempt(), None);
    assert_eq!(
        custom.change(ChangeOf::Attempt, &note),
        None,
        "there is no page to change"
    );
}

#[test]
fn new_timings_and_new_colours_film_again_and_changed_words_never_move_an_entrance() {
    let mut look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    custom.write();
    custom.came_right(look.filmed("one", &[1, 4], "one.mp4"));

    // The same words said a little later: the entrance follows the word.
    let slower = SceneWords::new(
        look.words
            .words()
            .iter()
            .map(|word| SceneWord {
                word: word.word.clone(),
                start: word.start * 2,
            })
            .collect(),
    );
    let before = std::mem::replace(&mut look.words, slower);
    assert_eq!(custom.state(&look.wants()), CustomState::ToFilm);
    let times = custom.in_use().unwrap().slots.times(&look.words).unwrap();
    assert_eq!(times[&4], Duration::from_millis(3_200));
    look.words = before;
    assert_eq!(custom.state(&look.wants()), CustomState::Ready);

    // A word the page does not wait for says nothing of it.
    let kept = std::mem::replace(&mut look.words, words("A Lua move o oceano"));
    assert_eq!(custom.state(&look.wants()), CustomState::Ready);

    // Colours and length.
    look.words = kept;
    look.colours.accent = Rgb(1, 2, 3);
    assert_eq!(custom.state(&look.wants()), CustomState::ToFilm);
    look = Look::new("A Lua puxa o oceano");
    look.length = Duration::from_secs(6);
    assert_eq!(custom.state(&look.wants()), CustomState::ToFilm);

    // Other words: it stands and says so, until the user settles them.
    look = Look::new("Hoje a Lua puxa tudo");
    assert_eq!(custom.state(&look.wants()), CustomState::WordsChanged);
    assert!(CustomState::WordsChanged.holds(true));
    assert_eq!(
        custom.in_use().unwrap().wanted_fingerprint(&look.wants()),
        None
    );
    assert!(!custom.keep_clip(&look.wants()));
    assert!(custom.film_with_new_words(&look.words));
    // Said at the same times, they make the very clip there is.
    assert_eq!(custom.state(&look.wants()), CustomState::Ready);
    let slots = custom.in_use().unwrap().slots.slots();
    assert_eq!((slots[0].at, slots[0].word.as_str()), (1, "a"));
    assert_eq!((slots[1].at, slots[1].word.as_str()), (4, "tudo"));

    // *Keep this clip*, until something changes again.
    look.length = Duration::from_secs(6);
    assert_eq!(custom.state(&look.wants()), CustomState::ToFilm);
    assert!(custom.keep_clip(&look.wants()));
    assert_eq!(custom.state(&look.wants()), CustomState::Ready);
    look.length = Duration::from_secs(7);
    assert_eq!(custom.state(&look.wants()), CustomState::ToFilm);
}

#[test]
fn slots_past_a_shorter_narration_point_at_its_last_word() {
    let long = words("A Lua puxa o oceano duas vezes");
    let map = SlotMap::offered(&long, None).of_page(&BTreeSet::from([0, 3, 6]));
    let short = words("A Lua puxa");
    assert_eq!(map.times(&short), None);
    let now = map.on_the_words_now(&short);
    assert_eq!(
        now.slots().iter().map(|slot| slot.at).collect::<Vec<_>>(),
        [0, 2, 2]
    );
    assert_eq!(now.numbers(), BTreeSet::from([0, 3, 6]));
    assert_eq!(now.times(&short).unwrap()[&6], Duration::from_millis(800));

    // With no words at all, everything starts with the scene.
    let silent = map.on_the_words_now(&SceneWords::default());
    assert_eq!(
        silent.times(&SceneWords::default()).unwrap()[&6],
        Duration::ZERO
    );
    assert_eq!(silent.times(&short), None);
}

#[test]
fn a_page_changed_after_its_words_did_keeps_its_own_variables() {
    let old = words("A Lua puxa o oceano duas vezes");
    let base = SlotMap::offered(&old, None).of_page(&BTreeSet::from([2, 6]));
    let now = words("Ela puxa");
    let offered = SlotMap::offered(&now, Some(&base));
    let table: Vec<(u32, usize, &str)> = offered
        .slots()
        .iter()
        .map(|slot| (slot.slot, slot.at, slot.word.as_str()))
        .collect();
    assert_eq!(
        table,
        [
            (0, 0, "ela"),
            (1, 1, "puxa"),
            (2, 1, "puxa"),
            (6, 1, "puxa")
        ]
    );
}

#[test]
fn a_versions_slots_move_as_cues_do_and_ask_first() {
    let from = words("A Lua puxa o oceano duas vezes");
    let to = words("The Moon pulls the ocean twice every day now");
    let map = SlotMap::offered(&from, None).of_page(&BTreeSet::from([1, 4]));
    let moved = map.moved(from.len(), &to);
    for (slot, at) in moved.slots().iter().zip([1, 4]) {
        let cue = crate::Cue::on(&from, at)
            .unwrap()
            .moved(from.len(), &to)
            .unwrap();
        assert_eq!((slot.at, &slot.word), (cue.at, &cue.word));
    }
    // It asks even where every word is in its place.
    assert!(!moved.holds(&to));
    assert!(moved.on_the_words_now(&to).holds(&to));
    // The same narration in another channel needs no asking.
    assert!(map.moved(from.len(), &from).holds(&from));
    // In another language even a page that waits for no word asks.
    let look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    custom.write();
    custom.came_right(look.filmed("one", &[], "one.mp4"));
    let mut version = custom.clone().for_a_version(&HashMap::new(), true);
    let same = custom.for_a_version(&HashMap::new(), false);
    assert_eq!(same.state(&look.wants()), CustomState::ToFilm);
    version = version.moved(look.words.len(), &look.words);
    assert_eq!(version.state(&look.wants()), CustomState::WordsChanged);
    assert!(version.film_with_new_words(&look.words));
    assert_eq!(version.state(&look.wants()), CustomState::ToFilm);
}

#[test]
fn a_clip_filmed_for_a_page_that_went_is_let_go() {
    let look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    custom.write();
    custom.came_right(look.filmed("one", &[1], "one.mp4"));
    let clip = look.clip(custom.in_use().unwrap(), "again.mp4");
    assert_eq!(
        custom.add_clip("another page", clip.clone(), Vec::new()),
        Some("again.mp4".into())
    );
    let late = CodeFinding::EmptyStart;
    assert_eq!(
        custom.add_clip("one", clip, vec![late.clone()]),
        Some("one.mp4".into())
    );
    assert_eq!(custom.in_use().unwrap().findings, [late]);
}

#[test]
fn what_a_scene_keeps_reads_back_and_a_newer_one_is_not_touched() {
    let look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Found);
    custom.write();
    let mut one = look.filmed("one", &[1], "one.mp4");
    let entry = DossierEntryId::new();
    one.numbers = vec![
        PageNumber {
            number: "24,9".into(),
            origin: NumberOrigin::Entry {
                id: Some(entry.to_string()),
            },
        },
        PageNumber {
            number: "10".into(),
            origin: NumberOrigin::Scale,
        },
    ];
    custom.came_right(one);
    custom.write();
    let text = StoredCustomScene::of(custom.clone()).text();
    let read = StoredCustomScene::read(text.clone());
    assert_eq!(read.scene(), Some(&custom));
    assert_eq!(custom.former(), SceneKind::Found);

    // Entries go under their new ids, and one not copied names none.
    let copy = DossierEntryId::new();
    let renamed = custom.clone().with_entries(&HashMap::from([(entry, copy)]));
    assert_eq!(renamed.in_use().unwrap().numbers[0].entry(), Some(copy));
    let lost = custom.clone().with_entries(&HashMap::new());
    assert_eq!(lost.in_use().unwrap().numbers[0].entry(), None);
    // A version takes the page, and neither the clip nor the writing.
    let version = custom.for_a_version(&HashMap::from([(entry, copy)]), false);
    assert_eq!(version.writing(), None);
    assert_eq!(version.in_use().unwrap().page, "one");
    assert_eq!(version.clip(), None);
    assert_eq!(version.in_use().unwrap().numbers[0].entry(), Some(copy));

    for newer in [
        text.replacen("\"format\":1", "\"format\":2", 1),
        text.replacen("\"contract\":1", "\"contract\":2", 1),
        text.replacen("\"subject\"", "\"topic\"", 1),
    ] {
        let read = StoredCustomScene::read(newer.clone());
        assert_eq!(read.scene(), None);
        assert_eq!(read.text(), newer);
        assert_eq!(read.clip().unwrap().file, "one.mp4");
        assert_eq!(read.files().collect::<Vec<_>>(), ["one.mp4"]);
    }
    // A name that leaves the folder is no file of the scene's.
    let hostile =
        r#"{"format":9,"in_use":{"clip":{"file":"../../secret"}},"x":[{"file":"C:\\a"}]}"#;
    assert_eq!(StoredCustomScene::read(hostile.into()).files().count(), 0);
}

#[test]
fn a_number_needs_an_origin_that_holds_it() {
    let listed = |number: &str, origin| PageNumber {
        number: number.into(),
        origin,
    };
    let entry = DossierEntryId::new();
    let from_entry = NumberOrigin::Entry {
        id: Some(entry.to_string()),
    };
    let numbers = [
        listed("1.250", NumberOrigin::Narration),
        listed("77", NumberOrigin::Narration),
        listed("24,9 bilhões", from_entry.clone()),
        listed("1969", from_entry),
        listed("100%", NumberOrigin::Scale),
    ];
    let shown = [
        "1.250 km".to_owned(),
        "77".into(),
        "24,9".into(),
        "em 1969".into(),
        "100".into(),
        "1977, 1977".into(),
        "nada".into(),
    ];
    let missing = no_origin(
        &shown,
        &numbers,
        ContentLanguage::Portuguese,
        "São 1.250 quilômetros em 1977",
        ContentLanguage::Portuguese,
        |id| (id == entry).then(|| vec!["São 24,9 bilhões".into(), "1968".into()]),
    );
    // 77 is no part of 1977; 1969 is not in its entry; 1977 is not listed.
    assert_eq!(missing, ["77", "1969", "1977"]);
}

mod on_a_scene {
    use super::*;
    use crate::{
        GenerationId, NarrationId, ProfileId, Scene, ScenePlan, ScenePlanId, ScenePlanRecord,
        ScenePrompt, SceneRecord, VideoProjectId,
    };

    fn plan(scenes: usize) -> ScenePlan {
        let owner = ProfileId::new();
        let project = VideoProjectId::new();
        ScenePlan::restore(ScenePlanRecord {
            id: ScenePlanId::new(),
            project,
            owner,
            narration: NarrationId::new(),
            generation: generation(project, owner),
            scenes: (0..scenes)
                .map(|at| {
                    Scene::restore(SceneRecord {
                        start: Duration::from_secs(at as u64 * 5),
                        end: Duration::from_secs((at as u64 + 1) * 5),
                        text: "A Lua puxa o oceano".into(),
                        generated_prompt: ScenePrompt::new("the sea").unwrap(),
                        prompt: ScenePrompt::new("the sea").unwrap(),
                        image: None,
                        pending: None,
                        failure: Some(JobFailureKind::Files),
                        motion_prompt: None,
                        clip_model: None,
                        clip: None,
                        pending_clip: None,
                        clip_failure: None,
                    })
                })
                .collect(),
            updated_at: SystemTime::UNIX_EPOCH,
        })
    }

    fn generation(project: VideoProjectId, owner: ProfileId) -> crate::Generation {
        crate::Generation {
            id: GenerationId::new(),
            owner,
            project,
            provider: crate::Provider::Claude,
            model: "claude-opus-5-6".into(),
            template: crate::TemplateUsed {
                id: crate::TemplateVersionId::new(),
                number: 1,
            },
            instructions: String::new(),
            prompt: String::new(),
            output: String::new(),
            usage: crate::TokenUsage::default(),
            generated_at: SystemTime::UNIX_EPOCH,
            job: None,
        }
    }

    #[test]
    fn a_custom_scene_is_undrawn_and_not_free() {
        let mut plan = plan(2);
        let now = SystemTime::now();
        assert_eq!(
            plan.set_scene_custom(0, None, now),
            Err(crate::CustomError::NoSubject)
        );
        assert_eq!(
            plan.set_scene_custom(9, Some(&subject()), now),
            Err(crate::CustomError::NoSuchScene(9))
        );
        assert_eq!(plan.set_scene_custom(0, Some(&subject()), now), Ok(true));
        assert_eq!(plan.set_scene_custom(0, Some(&subject()), now), Ok(false));
        let scene = &plan.scenes()[0];
        assert!(scene.is_custom_scene() && scene.is_undrawn());
        assert!(!scene.needs_drawing() && !scene.can_animate());
        assert_eq!(scene.picture(), None);
        assert_eq!(scene.failure(), None);
        assert_eq!(plan.missing_images(), [1]);
        // An ad's product never allows it.
        assert!(!crate::ProductPictures::default().allows(SceneKind::Custom));
    }

    #[test]
    fn turned_back_it_shows_what_it_had_and_turned_again_its_page() {
        let look = Look::new("A Lua puxa o oceano");
        let mut plan = plan(1);
        let now = SystemTime::now();
        plan.set_scene_custom(0, Some(&subject()), now).unwrap();
        let custom = plan.scene_mut(0, now).unwrap().custom_scene_mut().unwrap();
        custom.write();
        custom.came_right(look.filmed("one", &[1], "one.mp4"));
        assert_eq!(plan.scenes()[0].own_clip(), Some("one.mp4"));
        assert_eq!(plan.paid_custom_scenes(), 1);

        assert_eq!(plan.leave_custom(0, now), Ok(true));
        let scene = &plan.scenes()[0];
        assert_eq!(scene.kind(), SceneKind::Drawn);
        assert_eq!(scene.own_clip(), None);
        // Its clip is still the scene's, and goes to no model.
        assert!(scene.files().any(|file| file == "one.mp4"));
        assert!(plan.drawn_by_bardo("one.mp4"));
        assert_eq!(plan.leave_custom(0, now), Ok(false));

        assert_eq!(plan.set_scene_custom(0, None, now), Ok(true));
        assert_eq!(
            plan.scenes()[0].custom_state(&look.wants()),
            Some(CustomState::Ready)
        );
    }

    #[test]
    fn it_goes_back_to_the_kind_it_was() {
        let mut plan = plan(1);
        let now = SystemTime::now();
        let composition = StoredComposition::read("{}".into());
        *plan.scene_mut(0, now).unwrap() = plan.scenes()[0]
            .clone()
            .with_kind(SceneKind::Composed, None, None)
            .with_composition(Some(composition), None);
        plan.set_scene_custom(0, Some(&subject()), now).unwrap();
        plan.leave_custom(0, now).unwrap();
        assert_eq!(plan.scenes()[0].kind(), SceneKind::Composed);
        // Turned drawn by hand meanwhile, that is what it goes back to.
        plan.set_scene_drawn(0, now).unwrap();
        plan.set_scene_custom(0, None, now).unwrap();
        plan.leave_custom(0, now).unwrap();
        assert_eq!(plan.scenes()[0].kind(), SceneKind::Drawn);
    }

    #[test]
    fn a_scene_whose_page_went_reads_as_drawn() {
        let scene = plan(1).scenes()[0]
            .clone()
            .with_kind(SceneKind::Custom, None, None)
            .with_custom(None);
        assert_eq!(scene.kind(), SceneKind::Drawn);
    }
}

#[test]
fn a_record_that_names_a_file_elsewhere_plays_and_deletes_nothing() {
    let look = Look::new("A Lua puxa o oceano");
    let mut custom = CustomScene::new(&subject(), SceneKind::Drawn);
    custom.write();
    custom.came_right(look.filmed("one", &[1], "scene-1.mp4"));
    let text = custom.to_json();
    assert!(StoredCustomScene::read(text.clone()).scene().is_some());
    for elsewhere in ["../scene-1.mp4", "C:scene-1.mp4", "a/scene-1.mp4", ""] {
        let stored = StoredCustomScene::read(text.replace("scene-1.mp4", elsewhere));
        assert!(stored.scene().is_none());
        assert_eq!(stored.clip(), None);
        assert_eq!(stored.files().count(), 0);
    }
}

/// A page kept by a version in another language writes its numbers the way
/// of the language it was written in; the narration beside it does not.
#[test]
fn a_page_in_another_language_is_read_in_its_own() {
    let missing = |page| {
        no_origin(
            &["1.250 km".to_owned()],
            &[PageNumber {
                number: "1.250 km".into(),
                origin: NumberOrigin::Narration,
            }],
            page,
            "It is 1,250 kilometers away",
            ContentLanguage::English,
            |_| None,
        )
    };
    assert!(missing(ContentLanguage::Portuguese).is_empty());
    assert_eq!(missing(ContentLanguage::English).len(), 1);
}
