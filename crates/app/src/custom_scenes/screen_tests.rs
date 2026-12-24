//! What the screens read of custom scenes and of the browsers (#742).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bardo_domain::{ChangeOf, Checker, CustomState, Money, Provider, TextModelRef, TextProvider};
use bardo_media::ffmpeg::Monitor;
use bardo_media::filmer::{
    BrowserFailure, BrowserProgram, FilmError, Filmed, Scene, SinkMaker, Step, Stills,
};

use super::testing::{BROWSER, FakeFilmer, room};
use super::{BrowserStanding, FilmRoom, PageFilmer};
use crate::custom_scenes::tests::{Set, page, right, written};
use crate::scenes::tests::{Harness, wait_done};
use crate::{BudgetConsent, CustomSceneError, Text};

#[test]
fn a_computer_says_whether_it_films_once_its_browsers_were_tested() {
    let filmer = Arc::new(FakeFilmer::default());
    let room = room(&filmer);
    assert_eq!(room.standing(), BrowserStanding::Unknown);
    assert_eq!(room.tested(), None);

    assert!(room.begin_test());
    assert!(!room.begin_test(), "one test at a time");
    assert_eq!(room.standing(), BrowserStanding::Testing);
    *filmer.no_browser.lock().unwrap() = true;
    room.test_all(&());
    assert!(!room.is_testing());
    assert_eq!(room.standing(), BrowserStanding::NonePasses);
    let tested = room.tested().unwrap();
    assert_eq!(tested[0].result.as_ref().unwrap_err().step, Step::Start);

    *filmer.no_browser.lock().unwrap() = false;
    assert!(room.begin_test());
    room.test_all(&());
    assert_eq!(room.standing(), BrowserStanding::Passes);
    assert_eq!(room.tested().unwrap()[0].result.as_deref(), Ok(BROWSER));
    // While they are tested again, what passed stands.
    assert!(room.begin_test());
    assert_eq!(room.standing(), BrowserStanding::Passes);
}

/// Two browsers, of which only Chrome films.
struct OnlyChrome;

impl PageFilmer for OnlyChrome {
    fn stills(
        &self,
        _: Option<&Path>,
        _: &Scene<'_>,
        _: &[std::time::Duration],
        _: u32,
        _: &dyn Monitor,
    ) -> Result<Stills, FilmError> {
        Err(FilmError::Cancelled)
    }

    fn clip(
        &self,
        _: Option<&Path>,
        _: &Scene<'_>,
        _: SinkMaker<'_>,
        _: &dyn Monitor,
    ) -> Result<Filmed, FilmError> {
        Err(FilmError::Cancelled)
    }

    fn test(&self, path: &Path, _: &dyn Monitor) -> Result<String, FilmError> {
        if path == Path::new("chrome") {
            return Ok("Chrome/159".to_owned());
        }
        if path == Path::new("silent") {
            return Err(FilmError::Cancelled);
        }
        let failure = BrowserFailure {
            step: Step::Control,
            detail: "no answer".to_owned(),
        };
        Err(FilmError::CannotRun(vec![(
            BrowserProgram::at(path),
            failure,
        )]))
    }

    fn found(&self) -> Vec<BrowserProgram> {
        ["edge", "chrome"]
            .map(|name| BrowserProgram {
                name: name.to_owned(),
                path: PathBuf::from(name),
            })
            .into()
    }
}

#[test]
fn the_browser_picked_is_the_one_that_has_to_pass() {
    let room = FilmRoom::new(Arc::new(OnlyChrome), None);
    room.test_all(&());
    assert_eq!(room.standing(), BrowserStanding::Passes);
    room.choose(Some("edge".into()));
    assert_eq!(room.standing(), BrowserStanding::PickedFails);
    // One given by its path is not known until it is tested.
    room.choose(Some("other".into()));
    assert_eq!(room.standing(), BrowserStanding::Unknown);
    assert_eq!(room.test_all(&()).len(), 3);
    assert_eq!(room.standing(), BrowserStanding::PickedFails);
    room.choose(Some("chrome".into()));
    assert_eq!(room.standing(), BrowserStanding::Passes);
}

/// A test that ends with no word on the browser picked is not run again by
/// itself, or it would never end; picking another one asks again.
#[test]
fn a_test_with_no_answer_is_not_repeated_by_itself() {
    let room = FilmRoom::new(Arc::new(OnlyChrome), None);
    room.choose(Some("silent".into()));
    assert_eq!(room.standing(), BrowserStanding::Unknown);
    room.test_all(&());
    assert!(
        room.tested()
            .unwrap()
            .iter()
            .all(|b| b.program.path != Path::new("silent"))
    );
    assert_eq!(room.standing(), BrowserStanding::PickedFails);
    room.choose(Some("other".into()));
    assert_eq!(room.standing(), BrowserStanding::Unknown);
}

/// Filming that fails before any test leaves the test to be run: Settings
/// would else list only the browser that failed.
#[test]
fn a_failure_before_the_first_test_does_not_stand_for_one() {
    let s = Set::new();
    let room = s.app.film_room();
    *s.filmer().no_browser.lock().unwrap() = true;
    s.answers([written(&page("A sonda"))]);
    s.write();
    assert_eq!(s.state(), CustomState::Stopped);
    assert_eq!(room.tested(), None);
    assert_eq!(room.standing(), BrowserStanding::Unknown);
}

/// The step that failed while filming is what Settings says next, and not
/// the test that passed before.
#[test]
fn a_browser_that_stops_filming_no_longer_reads_as_passed() {
    let s = Set::new();
    let room = s.app.film_room();
    room.test_all(&());
    assert_eq!(room.standing(), BrowserStanding::Passes);
    *s.filmer().no_browser.lock().unwrap() = true;
    s.answers([written(&page("A sonda"))]);
    s.write();
    assert_eq!(s.state(), CustomState::Stopped);
    assert_eq!(room.standing(), BrowserStanding::NonePasses);
    assert!(room.tested().unwrap()[0].result.is_err());
}

/// Both figures are there before the scene is custom, and an ad has none.
#[test]
fn what_writing_costs_is_known_before_a_scene_is_custom() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    let custom = app.scenes(video.id).unwrap().custom;
    assert!(custom.scenes.is_empty() && custom.estimate.is_none());
    let (whole, change) = (custom.whole.unwrap(), custom.change.unwrap());
    assert!(whole.usual.total() > Money::default());
    assert!(whole.usual.total() < whole.most.total());
    assert!(change.most.total() > whole.most.total());
    assert_eq!(custom.checker, None);
    assert_eq!(
        app.custom_scene_price(None, None),
        Some(whole.most.total()),
        "what the channel's form says"
    );
}

#[test]
fn who_checks_is_named_when_it_is_another_model() {
    let mut s = Set::new();
    let ready = |s: &Set, provider| {
        let options = s.app.scene_writer_options();
        (options.iter()).any(|o| o.model.provider() == provider && o.ready)
    };
    assert!(!ready(&s, TextProvider::OpenAi));
    s.app
        .save_provider_key(Provider::OpenAi, "sk-proj-test-screen-0001")
        .unwrap();
    assert!(ready(&s, TextProvider::OpenAi) && ready(&s, TextProvider::Claude));
    let options = s.app.scene_writer_options();
    let of = |provider| {
        let of_provider = options.iter().find(|o| o.model.provider() == provider);
        of_provider.unwrap()
    };
    let whole = s.app.scenes(s.video).unwrap().custom.whole.unwrap();
    assert_eq!(
        of(TextProvider::Claude).per_scene,
        Some(whole.usual.total())
    );

    let openai: TextModelRef = of(TextProvider::OpenAi).model.clone();
    s.app.set_checker(Checker::Model(openai.clone())).unwrap();
    let custom = s.app.scenes(s.video).unwrap().custom;
    assert_eq!(custom.checker, Some(openai));
    assert_eq!(custom.whole.unwrap().most.providers.len(), 2);
}

#[test]
fn film_now_films_every_scene_that_waits() {
    let s = Set::new();
    s.answers([written(&page("A sonda")), right()]);
    s.write();
    let clip = s
        .app
        .custom_clip_path(s.video, &s.scene(), ChangeOf::InUse)
        .unwrap();
    assert!(clip.to_string_lossy().contains("filmed-"));
    assert!(matches!(
        s.app.film_all_now(s.video),
        Err(CustomSceneError::Nothing)
    ));
    // Its only browser is gone when the colours of its video change.
    *s.filmer().no_browser.lock().unwrap() = true;
    s.new_colours();
    let failed = s.app.scenes(s.video).unwrap().custom.filming.unwrap();
    wait_done(&s.app, failed.id());
    assert_eq!(s.app.scenes(s.video).unwrap().custom.holds().not_filmed, 1);
    *s.filmer().no_browser.lock().unwrap() = false;
    let job = s.app.film_all_now(s.video).unwrap();
    wait_done(&s.app, job);
    assert_eq!(s.state(), CustomState::Ready);
}

#[test]
fn a_refusal_is_said_in_words() {
    let s = Set::new();
    let empty = s.app.set_scene_custom(s.video, 0, "  ").unwrap_err();
    assert_eq!(empty.message(), Text::CustomSubjectEmpty);
    let long = "a".repeat(1_001);
    let long = s.app.set_scene_custom(s.video, 0, &long).unwrap_err();
    assert_eq!(long.message(), Text::CustomTooLong);
    let nothing = s.app.use_new_page(s.video, 0).unwrap_err();
    assert_eq!(nothing.message(), Text::CustomNothing);
    let write =
        s.app
            .write_custom_scene(s.video, 99, crate::CustomOrder::Write, BudgetConsent::Ask);
    assert_eq!(write.unwrap_err().message(), Text::SceneNotFound);
}

/// The editor names a custom scene by what it must show, and says that a
/// clip is missing, not an image.
#[test]
fn the_editor_names_a_custom_scene_by_what_it_must_show() {
    let s = Set::new();
    s.app.open_editor(s.video).unwrap();
    let view = s.app.editor_view(s.video).unwrap();
    assert_eq!(
        view.scenes[0].prompt,
        s.scene().custom_scene().unwrap().subject()
    );
    let problem = &view.problems()[0];
    assert!(problem.custom && problem.file.is_none(), "{problem:?}");
}
