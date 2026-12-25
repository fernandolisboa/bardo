//! The filmer with a real browser: the first of the usual ones on this
//! computer (Edge on Windows), or the one `BARDO_TEST_BROWSER` names.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use bardo_domain::{FrameShape, GraphicsColours, Rgb};
use image::RgbImage;
use serde_json::{Value, json};

use super::film::Guards;
use super::read::{Page, Words, read};
use super::trial::Listener;
use super::*;

/// A folder for one test's profiles and a browser to start in it. One test
/// films at a time, as Bardo does: beside others a picture may take longer
/// than it is given.
pub(super) struct Run {
    folder: tempfile::TempDir,
    pub program: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

static TURN: Mutex<()> = Mutex::new(());

impl Run {
    pub fn new() -> Run {
        Run {
            _turn: lock(&TURN),
            folder: tempfile::tempdir().unwrap(),
            program: std::env::var_os("BARDO_TEST_BROWSER")
                .map(PathBuf::from)
                .or_else(|| Some(found().first()?.path.clone()))
                .expect("these tests need Edge or Chrome on this computer"),
        }
    }

    fn profiles(&self) -> PathBuf {
        self.folder.path().join("profiles")
    }

    pub fn browser(&self) -> Browser {
        let patience = Patience::default().first_start;
        Browser::start(&self.program, &self.profiles(), patience, &Stop::new(false))
            .unwrap_or_else(|error| panic!("{error:?}"))
    }

    fn filmer(&self) -> Filmer {
        Filmer::new(self.profiles())
    }

    fn choice(&self) -> Choice<'_> {
        Choice::Program(&self.program)
    }

    /// No process of a browser of this run, and no file of one.
    fn assert_nothing_left(&self) {
        let processes = browser::processes_of(&self.profiles());
        assert!(processes.is_empty(), "left running: {processes:?}");
        let left: Vec<_> = std::fs::read_dir(self.profiles())
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        assert!(left.is_empty(), "left behind: {left:?}");
    }
}

const COLOURS: GraphicsColours = GraphicsColours {
    ground: Rgb(14, 20, 36),
    ground_end: Some(Rgb(27, 38, 64)),
    ink: Rgb(244, 241, 234),
    accent: Rgb(242, 177, 52),
    muted: Rgb(154, 163, 181),
};

static NO_WORDS: BTreeMap<u32, Duration> = BTreeMap::new();

fn scene(page: &Page) -> Scene<'_> {
    Scene {
        page,
        shape: FrameShape::Landscape,
        colours: &COLOURS,
        words: &NO_WORDS,
        length: Duration::from_secs(2),
    }
}

fn html(style: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{style}</style></head>\
         <body>{body}</body></html>"
    )
}

fn page(style: &str, body: &str) -> Page {
    read(&html(style, body), Words::Count(0)).unwrap_or_else(|why| panic!("{why:?}"))
}

/// A page Bardo's reading would refuse: heavy enough that no computer
/// draws a frame of it in time.
fn endless() -> Page {
    let layer = "<div style='position:absolute;inset:0;backdrop-filter:blur(90px) \
                 hue-rotate(9deg)'></div>";
    Page::unread("", &layer.repeat(4_000))
}

/// An encoder that keeps the frames.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<Vec<u8>>>>);

impl FrameSink for Kept {
    fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
        lock(&self.0).push(frame.to_vec());
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<(), MediaError> {
        Ok(())
    }
}

/// Stops after a time.
struct After(Instant, Duration);

impl Monitor for After {
    fn should_stop(&self) -> bool {
        self.0.elapsed() > self.1
    }
}

/// How long a listener stays quiet before it counts as silent.
const SILENCE: Duration = Duration::from_millis(100);

/// What each way out reaches of a listener of its own on this computer, in
/// tabs behind `guards`: its name, and what came or nothing. Each is waited
/// for up to `first`: short where silence is what the test wants, long
/// where a busy computer may be slow to let the browser out.
fn ways_out(
    browser: &Browser,
    guards: Guards,
    first: Duration,
) -> Vec<(&'static str, Option<String>)> {
    let stop = Stop::new(false);
    let patience = Duration::from_secs(20);
    let open: Vec<_> = hostile::WAYS
        .iter()
        .map(|(name, way)| {
            let listener = Listener::open().unwrap();
            let way = way.replace("AT", &listener.address());
            // As a page is filmed, but for the reading.
            let html = Page::unread("", &way).text();
            let tab = browser.wire().tab(patience, &stop).unwrap();
            film::send(&tab, &html, guards, patience, &stop).unwrap();
            (name, listener, tab)
        })
        .collect();
    std::thread::sleep(Duration::from_secs(3));
    open.into_iter()
        .map(|(name, listener, tab)| {
            // Each page was opened, or its silence would show nothing.
            assert!(!tab.crashed(), "{name}");
            // A browser may connect ahead and ask later: a request, where
            // one came, says more than a bare connection.
            let mut limit = first;
            let knocks: Vec<String> = std::iter::from_fn(|| {
                let said = listener.knocked(limit, &stop);
                limit = SILENCE;
                said
            })
            .collect();
            let asked = knocks
                .iter()
                .find(|said| said.starts_with("GET") || said.starts_with("POST"));
            let knock = asked.or(knocks.first()).cloned();
            tab.close();
            (*name, knock)
        })
        .collect()
}

fn assert_none_out(browser: &Browser, guards: Guards) {
    for (name, knock) in ways_out(browser, guards, SILENCE) {
        assert_eq!(knock, None, "{name}");
    }
}

#[test]
fn no_way_out_works_with_the_reading_bypassed() {
    let run = Run::new();
    let browser = run.browser();
    assert_none_out(&browser, Guards::ALL);
    drop(browser);
    run.assert_nothing_left();
}

#[test]
fn a_browser_with_no_network_holds_every_way_by_itself() {
    let run = Run::new();
    assert_none_out(&run.browser(), Guards::NONE);
}

/// The ways are real: with no guard at all each one knocks. Otherwise the
/// tests above would show nothing. And the guards of a tab hold alone what
/// they are there for, in a browser that has a network.
#[test]
fn every_way_out_works_in_a_browser_with_no_guard() {
    let run = Run::new();
    let (patience, stop) = (Patience::default().first_start, Stop::new(false));
    let browser = Browser::with_network(&run.program, &run.profiles(), patience, &stop).unwrap();
    let silent: Vec<&str> = ways_out(&browser, Guards::NONE, Duration::from_secs(20))
        .into_iter()
        .filter(|(_, knock)| knock.is_none())
        .map(|(name, _)| name)
        .collect();
    assert!(silent.is_empty(), "never knock: {silent:?}");
    // Each guard of a tab alone stops the requests it is there for. The
    // browser may still connect ahead of one it then does not make, so only
    // its own lack of a network holds every way.
    let one = |guards: Guards, held: &dyn Fn(&str) -> bool| {
        for (name, knock) in ways_out(&browser, guards, SILENCE) {
            let asked = knock.filter(|said| said != "a connection");
            assert!(
                asked.is_none() || !held(name),
                "{name} with {guards:?}: {asked:?}"
            );
        }
    };
    let none = Guards::NONE;
    one(
        Guards {
            intercept: true,
            ..none
        },
        &|name| name != "script: WebSocket",
    );
    one(
        Guards {
            policy: true,
            ..none
        },
        &|name| {
            name.starts_with("script")
                || ["picture", "font", "video", "style sheet"].contains(&name)
        },
    );
    one(
        Guards {
            no_scripts: true,
            ..none
        },
        &|name| name.starts_with("script"),
    );
}

/// Asks for the screen, the camera and the like as a page would after a
/// click, which is more than a page can do by itself.
fn asks(browser: &Browser, guards: Guards, what: &str) -> Value {
    let stop = Stop::new(false);
    let patience = Duration::from_secs(20);
    let tab = browser.wire().tab(patience, &stop).unwrap();
    let html = Page::unread("", "<p>x</p>").text();
    film::load(&tab, &html, guards, patience, &stop).unwrap();
    let asked = format!(
        "Promise.race([(async () => {what})().then(() => 'given', e => 'refused: ' + e.name), \
         new Promise(done => setTimeout(done, 1500, 'no answer'))])"
    );
    let answer = tab
        .call(
            "Runtime.evaluate",
            json!({ "expression": asked, "awaitPromise": true, "returnByValue": true,
                    "userGesture": true }),
            patience,
            &stop,
        )
        .unwrap();
    tab.close();
    answer["result"]["value"].clone()
}

#[test]
fn a_page_cannot_capture_the_screen_or_read_the_computer() {
    let run = Run::new();
    let browser = run.browser();
    for what in [
        "navigator.mediaDevices.getDisplayMedia({video:true})",
        "navigator.mediaDevices.getDisplayMedia({video:{displaySurface:'monitor'},audio:true})",
        "navigator.mediaDevices.getUserMedia({video:true})",
        "navigator.mediaDevices.getUserMedia({audio:true})",
        "navigator.clipboard.readText()",
        "queryLocalFonts()",
        "showOpenFilePicker()",
    ] {
        let answer = asks(&browser, Guards::ALL, what);
        assert!(
            answer.as_str().is_some_and(|it| it.starts_with("refused")),
            "{what}: {answer}"
        );
        // The screen stays out of reach even of a page with no guard: a
        // browser with no window has nobody to choose what is shared.
        if what.contains("getDisplayMedia") {
            let answer = asks(&browser, Guards::NONE, what);
            assert_ne!(answer, "given", "{what} with no guard");
        }
    }
    // Nor does a script of the page run at all, or a picture come from the
    // disk.
    let stop = Stop::new(false);
    let patience = Duration::from_secs(20);
    let tab = browser.wire().tab(patience, &stop).unwrap();
    let html = Page::unread(
        "",
        "<script>document.title='ran'</script>\
         <img id=i src='file:///C:/Windows/Web/Wallpaper/Windows/img0.jpg'>",
    )
    .text();
    film::load(&tab, &html, Guards::ALL, patience, &stop).unwrap();
    assert_eq!(tab.eval("document.title", patience, &stop).unwrap(), "");
    let shown = tab.eval("document.images[0].naturalWidth", patience, &stop);
    assert_eq!(shown.unwrap(), 0);
}

#[test]
fn a_page_that_never_finishes_drawing_ends_with_a_reason() {
    let run = Run::new();
    let filmer = Filmer::with_patience(
        run.profiles(),
        Patience {
            picture: Duration::from_millis(1_500),
            ..Patience::default()
        },
    );
    let page = endless();
    let kept = Kept::default();
    let filmed = filmer.clip(
        run.choice(),
        &scene(&page),
        &|| Ok(Box::new(kept.clone())),
        &(),
    );
    assert!(
        matches!(filmed, Err(FilmError::CannotBeDrawn(_))),
        "{filmed:?}"
    );
    run.assert_nothing_left();
}

#[test]
fn a_cancel_ends_the_browser_at_once() {
    let run = Run::new();
    let filmer = run.filmer();
    // Tested first, so that the cancel comes while it films.
    filmer.test(&run.program, &()).unwrap();
    let page = endless();
    let started = Instant::now();
    let filmed = filmer.clip(
        run.choice(),
        &scene(&page),
        &|| Ok(Box::new(Kept::default())),
        &After(started, Duration::from_secs(4)),
    );
    assert!(matches!(filmed, Err(FilmError::Cancelled)), "{filmed:?}");
    run.assert_nothing_left();
    let took = started.elapsed();
    assert!(took < Duration::from_secs(20), "ended after {took:?}");
}

/// Ends every process of the run's browser once it has taken some frames.
struct Killer {
    profiles: PathBuf,
    frames: u32,
    kills: Arc<AtomicU32>,
    most: u32,
}

impl FrameSink for Killer {
    fn write(&mut self, _: &[u8]) -> Result<(), MediaError> {
        self.frames += 1;
        if self.frames == 5 && self.kills.load(Ordering::Relaxed) < self.most {
            self.kills.fetch_add(1, Ordering::Relaxed);
            browser::end_strays(&self.profiles);
        }
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<(), MediaError> {
        Ok(())
    }
}

#[test]
fn a_browser_killed_half_way_is_started_again_once() {
    let run = Run::new();
    let filmer = run.filmer();
    let page = page("p{font:400 90px Anton}", "<p>Still here</p>");
    for (most, comes) in [(1, true), (9, false)] {
        let kills = Arc::new(AtomicU32::new(0));
        let filmed = filmer.clip(
            run.choice(),
            &scene(&page),
            &|| {
                Ok(Box::new(Killer {
                    profiles: run.profiles(),
                    frames: 0,
                    kills: Arc::clone(&kills),
                    most,
                }))
            },
            &(),
        );
        if comes {
            filmed.unwrap();
        } else {
            // The browser films the test page after it, so the page is at
            // fault as far as Bardo can tell.
            assert!(
                matches!(
                    filmed,
                    Err(FilmError::CannotBeDrawn(Undrawable::EndsTheBrowser))
                ),
                "{filmed:?}"
            );
            assert_eq!(kills.load(Ordering::Relaxed), 2);
        }
        run.assert_nothing_left();
    }
}

#[test]
fn a_page_whose_process_ends_is_told_apart_from_one_with_no_picture() {
    let run = Run::new();
    let browser = run.browser();
    let page = page("p{font:400 90px Anton}", "<p>Going</p>");
    let stop = Stop::new(false);
    let patience = Duration::from_secs(20);
    let tab = browser.wire().tab(patience, &stop).unwrap();
    film::load(&tab, &page.text(), Guards::ALL, patience, &stop).unwrap();
    let crashed = tab.call("Page.crash", json!({}), Duration::from_secs(5), &stop);
    assert_eq!(crashed, Err(wire::CallError::PageGone));
}

#[test]
fn twenty_blurs_over_the_whole_frame_cannot_be_drawn() {
    let run = Run::new();
    let blurs: String = (0..20)
        .map(|index| format!("<div class=\"b\" style=\"left:{index}px\">x</div>"))
        .collect();
    let page = page(
        ".b{position:absolute;top:0;width:1920px;height:1080px;\
         background:repeating-conic-gradient(#4080c040 0 10deg,#c0408040 0 20deg);\
         animation:m 2s linear both}\
         @keyframes m{from{filter:blur(60px)}to{filter:blur(180px)}}",
        &blurs,
    );
    let started = Instant::now();
    let filmed = run.filmer().stills(
        run.choice(),
        &scene(&page),
        &check_times(Duration::from_secs(2)),
        1_024,
        &(),
    );
    let took = started.elapsed();
    let refused = filmed.map(|filmed| filmed.findings);
    println!("{refused:?} after {took:?}");
    assert!(
        matches!(refused, Err(FilmError::CannotBeDrawn(_))),
        "{refused:?} after {took:?}"
    );
    run.assert_nothing_left();
}

#[test]
fn too_many_animations_cannot_be_drawn() {
    let run = Run::new();
    let page = page(
        "i{animation:m 1s both}@keyframes m{from{opacity:0}to{opacity:1}}",
        &"<i>x</i>".repeat(201),
    );
    let filmed = run
        .filmer()
        .stills(run.choice(), &scene(&page), &[SHOWN_BY], 512, &());
    assert!(matches!(
        filmed,
        Err(FilmError::CannotBeDrawn(Undrawable::TooManyAnimations(201)))
    ));
}

#[test]
fn a_word_with_no_time_films_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let page = read(
        &html(
            "p{animation:m 1s var(--w0) both}@keyframes m{from{opacity:0}to{opacity:1}}",
            "<p>x</p>",
        ),
        Words::Count(1),
    )
    .unwrap();
    let filmed = Filmer::new(folder.path().join("profiles")).stills(
        Choice::Automatic,
        &scene(&page),
        &[SHOWN_BY],
        512,
        &(),
    );
    assert!(matches!(filmed, Err(FilmError::NoTime(0))), "{filmed:?}");
}

#[test]
fn the_free_checks_name_each_fault() {
    let run = Run::new();
    let page = page(
        "body{background:var(--ground)}\
         p{position:absolute;margin:0;font:400 60px Barlow;color:#fff}\
         .out{left:0;top:0}.one{left:600px;top:400px}.two{left:620px;top:410px}\
         .small{left:600px;top:500px;font-size:20px}\
         .late{left:600px;top:600px;animation:late 1.9s both}\
         .ever{left:900px;top:600px;animation:ever 1s infinite}\
         @keyframes late{from{opacity:0.5}to{opacity:1}}\
         @keyframes ever{from{opacity:0.5}to{opacity:1}}",
        "<p class=\"out\">edge</p><p class=\"one\">first</p><p class=\"two\">second</p>\
         <p class=\"small\">tiny</p><p class=\"late\">late</p><p class=\"ever\">ever</p>",
    );
    let empty = self::page(
        "body{margin:0;height:1080px;background:linear-gradient(var(--ground),var(--ground2))}\
         p{font:400 90px Anton;color:var(--ink);margin:0;padding:300px;animation:m 0.4s 1s both}\
         @keyframes m{from{opacity:0}to{opacity:1}}",
        "<p>Later</p>",
    );
    let filmer = run.filmer();
    let times = check_times(Duration::from_secs(2));
    let find = |page: &Page| {
        filmer
            .stills(run.choice(), &scene(page), &times, 1_024, &())
            .unwrap()
            .findings
    };
    let found = find(&page);
    let text = |text: &str| text.to_owned();
    for expected in [
        Finding::Outside { text: text("edge") },
        Finding::TextOverText {
            text: text("first"),
            other: text("second"),
        },
        Finding::Small {
            text: text("tiny"),
            pixels: 20,
        },
        Finding::Late {
            animation: text("late"),
            milliseconds: 1_900,
        },
        Finding::Endless {
            animation: text("ever"),
            text: text("ever"),
        },
    ] {
        assert!(found.contains(&expected), "{expected:?} not in {found:?}");
    }
    assert_eq!(found.len(), 5, "{found:?}");
    assert_eq!(find(&empty), [Finding::EmptyStart]);
}

#[test]
fn a_typeface_that_is_not_bardos_is_told() {
    let run = Run::new();
    // Past the reading, which refuses the family.
    let page = Page::unread("", "<p style='font:90px serif;margin:300px'>Other</p>");
    let found = run
        .filmer()
        .stills(run.choice(), &scene(&page), &[SHOWN_BY], 512, &())
        .unwrap()
        .findings;
    assert!(
        matches!(&found[..], [Finding::Typeface { .. }]),
        "{found:?}"
    );
}

#[test]
fn a_sign_a_family_lacks_is_drawn_with_bardos_own() {
    let run = Run::new();
    let page = page(
        "p{margin:300px;font-size:90px;color:var(--ink)}\
         .a{font-family:Inter;font-weight:800}.b{font-family:Literata;font-weight:600}\
         .c{font-family:'Abril Fatface'}",
        "<p class='a'>√2 ≤ π</p><p class='b'>∑ ≈ ∞</p><p class='c'>5 ₽</p>",
    );
    let found = run
        .filmer()
        .stills(run.choice(), &scene(&page), &[SHOWN_BY], 512, &())
        .unwrap()
        .findings;
    assert!(
        !found
            .iter()
            .any(|finding| matches!(finding, Finding::Typeface { .. })),
        "{found:?}"
    );
}

#[test]
fn a_profile_left_by_a_killed_bardo_is_removed_and_one_in_use_stays() {
    let run = Run::new();
    let browser = run.browser();
    // Its name begins as that of the one in use does, less the end.
    let used = std::fs::read_dir(run.profiles()).unwrap().next().unwrap();
    let used = used.unwrap().path().display().to_string();
    let left = PathBuf::from(&used[..used.len() - 1]);
    std::fs::create_dir_all(left.join("profile/Default")).unwrap();
    std::fs::write(left.join("in-use"), "").unwrap();
    let other = run.profiles().join("mine");
    std::fs::create_dir_all(&other).unwrap();
    browser::sweep(&run.profiles());
    assert!(!left.exists());
    assert!(other.exists());
    // The browser under way is untouched.
    let answer = browser.wire().call(
        None,
        "Browser.getVersion",
        json!({}),
        Duration::from_secs(10),
        &Stop::new(false),
    );
    assert!(answer.is_ok(), "{answer:?}");
    drop(browser);
    std::fs::remove_dir(other).unwrap();
    run.assert_nothing_left();
}

#[test]
fn the_next_browser_films_when_one_fails_and_an_updated_one_is_tested_again() {
    let run = Run::new();
    let filmer = run.filmer();
    let (missing, real) = (
        BrowserProgram::at(&run.folder.path().join("missing")),
        BrowserProgram::at(&run.program),
    );
    // As left by a version that passed and was replaced since.
    filmer.learn(&real.path, Ok("Chrome/1.0".to_owned()));
    let stop = Stop::new(false);
    let ((), version) = filmer
        .with_first_of(vec![missing.clone(), real.clone()], &stop, &|_| Ok(()))
        .unwrap();
    let known = lock(&filmer.known).clone();
    assert_eq!(known[&real.path], Ok(version));
    assert!(matches!(&known[&missing.path], Err(failure) if failure.step == Step::Start));
    let none = filmer.with_first_of(vec![missing], &stop, &|_| Ok(()));
    assert!(
        matches!(&none, Err(FilmError::CannotRun(tried)) if tried.len() == 1),
        "{none:?}"
    );
}

#[test]
fn a_page_cannot_show_its_head() {
    let run = Run::new();
    let page = page(
        "*{display:block}body{margin:0;background:var(--ground)}\
         p{margin:300px;font:400 90px Anton;color:var(--ink)}",
        "<p>Alone</p>",
    );
    let found = run
        .filmer()
        .stills(run.choice(), &scene(&page), &[SHOWN_BY], 512, &())
        .unwrap()
        .findings;
    assert!(
        !found
            .iter()
            .any(|finding| matches!(finding, Finding::Typeface { .. })),
        "{found:?}"
    );
}

/// Six of the spike's pages, the times each is compared at in milliseconds,
/// and the frames in `tests/fixtures/custom-scenes/frames`.
const STORED: [&str; 6] = [
    "01-tides",
    "02-iceberg",
    "11-terminal",
    "15-piston",
    "19-chess-fork",
    "20-noise",
];
const COMPARED: [usize; 3] = [40, 87, 149];

fn stored(id: &str) -> (Page, FrameShape, GraphicsColours, BTreeMap<u32, Duration>) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/custom-scenes");
    let list: Value =
        serde_json::from_slice(&std::fs::read(folder.join("scenes.json")).unwrap()).unwrap();
    let entry = list
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap();
    let colour = |name: &str| {
        let hex = entry["colours"][name].as_str().unwrap();
        let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        Rgb(part(1), part(3), part(5))
    };
    let words = entry["narration"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .count();
    let text = std::fs::read_to_string(folder.join(format!("{id}.html"))).unwrap();
    (
        read(&text, Words::Count(words)).unwrap(),
        if entry["shape"] == "vertical" {
            FrameShape::Vertical
        } else {
            FrameShape::Landscape
        },
        GraphicsColours {
            ground: colour("ground"),
            ground_end: Some(colour("ground2")),
            ink: colour("ink"),
            accent: colour("accent"),
            muted: colour("muted"),
        },
        (0..words as u32)
            .map(|word| {
                (
                    word,
                    Duration::from_millis(100) + Duration::from_millis(4_300) * word / words as u32,
                )
            })
            .collect(),
    )
}

fn film_stored(filmer: &Filmer, run: &Run, id: &str) -> Vec<RgbImage> {
    let (page, shape, colours, words) = stored(id);
    let kept = Kept::default();
    let started = Instant::now();
    let filmed = filmer
        .clip(
            run.choice(),
            &Scene {
                page: &page,
                shape,
                colours: &colours,
                words: &words,
                length: Duration::from_secs(5),
            },
            &|| Ok(Box::new(kept.clone())),
            &(),
        )
        .unwrap();
    println!("{id}: {:?}, {:?}", started.elapsed(), filmed.findings);
    let frames = lock(&kept.0);
    assert_eq!(frames.len(), 150);
    COMPARED
        .iter()
        .map(|index| {
            let frame = image::load_from_memory(&frames[*index]).unwrap().to_rgb8();
            assert_eq!(frame.dimensions(), shape.size());
            small(&frame)
        })
        .collect()
}

fn small(frame: &RgbImage) -> RgbImage {
    let (width, height) = frame.dimensions();
    image::imageops::resize(
        frame,
        width / 4,
        height / 4,
        image::imageops::FilterType::Triangle,
    )
}

fn stored_frame(id: &str, index: usize) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/custom-scenes/frames")
        .join(format!("{id}-{index}.png"))
}

#[test]
fn six_stored_pages_film_as_they_did() {
    let run = Run::new();
    let filmer = run.filmer();
    let mut wrong = Vec::new();
    for id in STORED {
        for (index, frame) in COMPARED.iter().zip(film_stored(&filmer, &run, id)) {
            let expected = image::open(stored_frame(id, *index)).unwrap().to_rgb8();
            let share = trial::off(&expected, &frame) as f64 / expected.pixels().len() as f64;
            println!("{id} frame {index}: {:.3}% off", share * 100.0);
            if share > 0.01 {
                wrong.push(format!("{id} frame {index}: {:.1}% off", share * 100.0));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    run.assert_nothing_left();
}

/// `cargo test -p bardo-media writes_the_stored_frames -- --ignored`, then
/// look at them.
#[test]
#[ignore = "writes files of the repository"]
fn writes_the_stored_frames() {
    let run = Run::new();
    let filmer = run.filmer();
    for id in STORED {
        for (index, frame) in COMPARED.iter().zip(film_stored(&filmer, &run, id)) {
            let path = stored_frame(id, *index);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            frame.save(path).unwrap();
        }
    }
}
