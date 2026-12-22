//! The test every browser takes before it films (#740), against a stand-in
//! that fails each of its steps, and a clip through the media sidecar.
//! Needs Edge or Chrome, or the browser `BARDO_TEST_BROWSER` names.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bardo_domain::{FrameShape, GraphicsColours, Rgb};
use bardo_media::ffmpeg::{Ffmpeg, VideoEncoder};
use bardo_media::filmer::read::{Words, read};
use bardo_media::filmer::{Choice, FilmError, Filmer, Patience, Scene, Step, check_times, found};

fn real() -> PathBuf {
    std::env::var_os("BARDO_TEST_BROWSER")
        .map(PathBuf::from)
        .or_else(|| Some(found().first()?.path.clone()))
        .expect("these tests need Edge or Chrome on this computer")
}

/// One at a time, as Bardo does.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The stand-in in `folder`, failing as `how` says.
fn standin(folder: &Path, how: &str) -> PathBuf {
    let built = Path::new(env!("CARGO_BIN_EXE_browser-standin"));
    let program = folder.join(built.file_name().unwrap());
    std::fs::copy(built, &program).unwrap();
    let real = real();
    std::fs::write(
        program.with_extension("how"),
        format!("{how}\n{}", real.display()),
    )
    .unwrap();
    program
}

/// The step the stand-in fails, or none, and nothing left behind.
fn failed(how: &str, patience: Patience) -> Option<Step> {
    let _turn = turn();
    let folder = tempfile::tempdir().unwrap();
    let program = standin(folder.path(), how);
    let profiles = folder.path().join("profiles");
    let filmer = Filmer::with_patience(profiles.clone(), patience);
    let step = match filmer.test(&program, &()) {
        Ok(version) => {
            println!("{how}: passed, {version}");
            None
        }
        Err(FilmError::CannotRun(tried)) => {
            println!("{how}: {}", tried[0].1);
            Some(tried[0].1.step)
        }
        Err(error) => panic!("{how}: {error}"),
    };
    let left: Vec<_> = std::fs::read_dir(&profiles)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{how}: left behind {left:?}");
    step
}

fn usual() -> Patience {
    Patience::default()
}

#[test]
fn a_browser_that_is_itself_passes() {
    assert_eq!(failed("is itself", usual()), None);
}

#[test]
fn a_browser_that_ends_at_once_did_not_start() {
    assert_eq!(failed("ends", usual()), Some(Step::Start));
    let folder = tempfile::tempdir().unwrap();
    let profiles = folder.path().join("profiles");
    let filmer = Filmer::new(profiles.clone());
    let tried = filmer.test(&folder.path().join("no-such-browser"), &());
    assert_eq!(std::fs::read_dir(profiles).unwrap().count(), 0);
    assert!(
        matches!(&tried, Err(FilmError::CannotRun(tried)) if tried[0].1.step == Step::Start),
        "{tried:?}"
    );
}

#[test]
fn a_browser_that_never_answers_did_not_open_its_control_channel() {
    let patience = Patience {
        first_start: Duration::from_secs(3),
        ..usual()
    };
    assert_eq!(failed("never answers", patience), Some(Step::Control));
}

#[test]
fn a_browser_whose_pages_die_opened_none() {
    let patience = Patience {
        answer: Duration::from_secs(8),
        ..usual()
    };
    assert_eq!(failed("draws no page", patience), Some(Step::NoPage));
}

#[test]
fn a_browser_with_other_typefaces_drew_the_page_wrong() {
    assert_eq!(
        failed("draws other typefaces", usual()),
        Some(Step::DrewWrong)
    );
}

#[test]
fn a_browser_that_ignores_the_network_guard_is_not_offered() {
    assert_eq!(failed("has a network", usual()), Some(Step::Network));
}

#[test]
fn a_test_that_does_not_end_in_time_took_too_long() {
    let patience = Patience {
        test: Duration::from_millis(150),
        ..usual()
    };
    assert_eq!(failed("is itself", patience), Some(Step::TookTooLong));
}

#[test]
fn opera_is_never_started() {
    let folder = tempfile::tempdir().unwrap();
    let filmer = Filmer::new(folder.path().join("profiles"));
    let tried = filmer.test(&folder.path().join("Opera GX").join("opera.exe"), &());
    assert!(
        matches!(&tried, Err(FilmError::CannotRun(tried)) if tried[0].1.step == Step::LeftOut),
        "{tried:?}"
    );
}

#[test]
fn a_page_becomes_a_clip() {
    let _turn = turn();
    let folder = tempfile::tempdir().unwrap();
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/custom-scenes/02-iceberg.html"),
    )
    .unwrap();
    let page = read(&text, Words::Count(15)).unwrap();
    let words: BTreeMap<u32, Duration> = (0..15)
        .map(|word| (word, Duration::from_millis(100 * u64::from(word))))
        .collect();
    let scene = Scene {
        page: &page,
        shape: FrameShape::Landscape,
        colours: &GraphicsColours {
            ground: Rgb(30, 39, 51),
            ground_end: None,
            ink: Rgb(238, 242, 246),
            accent: Rgb(94, 184, 255),
            muted: Rgb(154, 168, 184),
        },
        words: &words,
        length: Duration::from_millis(2_500),
    };
    let filmer = Filmer::new(folder.path().join("profiles"));
    let program = real();
    let ffmpeg = Ffmpeg::locate().unwrap();
    let clip = folder.path().join("clip.mp4");
    filmer
        .clip(
            Choice::Program(&program),
            &scene,
            &|| ffmpeg.filmed_writer(&clip, VideoEncoder::OpenH264),
            &(),
        )
        .unwrap();
    let info = ffmpeg.probe(&clip).unwrap();
    let video = info.video.expect("a picture");
    assert_eq!((video.width, video.height), (1920, 1080));
    assert_eq!(info.duration, Duration::from_millis(2_500));
    // Its frames come as asked for, no larger than asked.
    let times = check_times(scene.length);
    let stills = filmer
        .stills(Choice::Program(&program), &scene, &times, 1_024, &())
        .unwrap()
        .stills;
    assert_eq!(
        stills.iter().map(|still| still.at).collect::<Vec<_>>(),
        times
    );
}
