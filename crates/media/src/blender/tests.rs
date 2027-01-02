//! With a real Blender, behind the real wall. `BARDO_TEST_BLENDER` names its
//! program, else the one Bardo would find is used; with none these pass and
//! say so, unless `BARDO_REQUIRE_BLENDER` is set, as on CI.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::drawing::{Part, Saved};
use super::trial::{KNOWN, Traps, hostile_scene, judge, lines_of};
use super::*;
use crate::ffmpeg::FrameSink;

/// One at a time: they count the changes of one clipboard and look for what
/// is left of a run.
static ONE: Mutex<()> = Mutex::new(());

struct Yard {
    _one: MutexGuard<'static, ()>,
    home: tempfile::TempDir,
    blender: BlenderProgram,
    blenders: Blenders,
}

fn yard() -> Option<Yard> {
    yard_with(Patience {
        knock: Duration::from_secs(5),
        ..Patience::default()
    })
}

fn yard_with(patience: Patience) -> Option<Yard> {
    let blender = match std::env::var_os("BARDO_TEST_BLENDER") {
        Some(path) => Some(BlenderProgram::at(Path::new(&path))),
        None => found().into_iter().next(),
    };
    let Some(blender) = blender else {
        assert!(
            std::env::var_os("BARDO_REQUIRE_BLENDER").is_none(),
            "no Blender here"
        );
        eprintln!("skipped: no Blender on this computer");
        return None;
    };
    let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let home = tempfile::tempdir().unwrap();
    let blenders = Blenders::with_patience(home.path().join("runs"), patience);
    Some(Yard {
        _one: one,
        home,
        blender,
        blenders,
    })
}

impl Yard {
    fn runs(&self) -> PathBuf {
        self.home.path().join("runs")
    }

    /// Nothing of any run is left: no folder, container or process.
    fn is_clean(&self) {
        let left: Vec<_> = std::fs::read_dir(self.runs())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        assert!(left.is_empty(), "left: {left:?}");
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|_| cfg!(windows)) {
            let left: Vec<_> = std::fs::read_dir(Path::new(&local).join("Packages"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name())
                .filter(|name| name.to_string_lossy().starts_with("Bardo.Scene."))
                .collect();
            assert!(left.is_empty(), "containers left: {left:?}");
        }
        let left = self.processes();
        assert!(left.is_empty(), "alive: {left:?}");
    }

    fn processes(&self) -> Vec<String> {
        let mut system = sysinfo::System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            sysinfo::ProcessRefreshKind::new().with_cmd(sysinfo::UpdateKind::Always),
        );
        let runs = self.runs().to_string_lossy().into_owned();
        system
            .processes()
            .values()
            .filter(|process| {
                process
                    .cmd()
                    .iter()
                    .any(|word| word.to_string_lossy().contains(&runs))
            })
            .map(|process| format!("{:?}", process.name()))
            .collect()
    }

    fn bench(&self) -> Bench<'_> {
        self.blenders.bench(&self.blender, &())
    }

    fn build(&self, script: &str) -> Result<Saved, DrawError> {
        self.bench().build(&scene(script))
    }

    fn still(&self, script: &str) -> Result<Vec<Still>, DrawError> {
        self.blenders
            .stills(&self.blender, PROCESSOR, &scene(script), &[1], &())
            .map(|stills| stills.frames)
    }
}

const PROCESSOR: DrawsWith = DrawsWith {
    device: Device::Processor,
    apart: true,
};

fn scene(script: &str) -> Scene<'_> {
    Scene {
        script,
        files: &[],
        size: (64, 36),
        frames: 4,
        fps: 30,
        samples: 1,
    }
}

/// A camera, and a cube that moves in front of it.
const CUBE: &str = r#"
import bpy
scene = bpy.context.scene
def put(name, data, place):
    held = bpy.data.objects.new(name, data)
    held.location = place
    scene.collection.objects.link(held)
    return held
scene.camera = put("camera", bpy.data.cameras.new("camera"), (0, 0, 8))
mesh = bpy.data.meshes.new("cube")
mesh.from_pydata([(x, y, z) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)], [],
    [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)])
cube = put("cube", mesh, (-2, 0, 0))
cube.keyframe_insert("location", frame=1)
cube.location.x = 2
cube.keyframe_insert("location", frame=FRAMES)
light = put("light", bpy.data.lights.new("light", "SUN"), (0, 0, 5))
"#;

/// Tells that it runs, and never ends.
const FOREVER: &str = r#"
import pathlib, time
(pathlib.Path(FILES).parent.parent / "out" / "began").write_text("x")
while True:
    time.sleep(0.1)
"#;

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(120);
    while !done() {
        assert!(Instant::now() < until, "waited for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn has_begun(runs: &Path) -> bool {
    std::fs::read_dir(runs)
        .into_iter()
        .flatten()
        .flatten()
        .any(|run| run.path().join("room/out/began").exists())
}

/// Changes of the user's clipboard cannot be counted before there was one.
fn copy_something() {
    if cfg!(windows) {
        let done = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Set-Clipboard -Value canary"])
            .status()
            .unwrap();
        assert!(done.success());
    }
}

#[test]
fn a_blender_passes_the_test_and_nothing_is_left() {
    let Some(yard) = yard() else { return };
    copy_something();
    let steps = Mutex::new(Vec::new());
    let began = Instant::now();
    let trial = yard
        .blenders
        .test(&yard.blender, &|step| steps.lock().unwrap().push(step), &())
        .unwrap();
    println!("{} in {:?}", trial.report, began.elapsed());
    let passed = trial.outcome.expect("passed");
    assert_eq!(*steps.lock().unwrap(), TrialStep::ALL);
    assert!(Version::parse(&passed.version).unwrap().is_supported());
    let last = passed.devices.last().unwrap();
    assert_eq!(last.device, Device::Processor);
    assert!(last.outcome.as_ref().unwrap().apart);
    yard.is_clean();
}

/// Someone who copies a text meanwhile is not told that Blender failed.
#[cfg(windows)]
#[test]
fn a_copy_during_the_test_is_told_as_that() {
    let Some(yard) = yard() else { return };
    let mut copying = Command::new("powershell")
        .args(["-NoProfile", "-Command"])
        .arg("1..600 | % { Set-Clipboard -Value \"copied $_\"; Start-Sleep 1 }")
        .spawn()
        .unwrap();
    let trial = yard.blenders.test(&yard.blender, &|_| {}, &()).unwrap();
    copying.kill().unwrap();
    copying.wait().unwrap();
    assert_eq!(
        trial.outcome,
        Err((TrialStep::Wall, Fault::CopiedMeanwhile)),
        "{}",
        trial.report
    );
    assert!(trial.report.contains("once more"), "{}", trial.report);
    yard.is_clean();
}

/// A try that fails by itself says nothing about the wall: without it, the
/// same script gets through at each.
#[test]
fn without_the_wall_the_hostile_script_gets_through() {
    let Some(yard) = yard() else { return };
    copy_something();
    let traps = Traps::set(&yard.runs()).unwrap();
    let room = yard
        .bench()
        .room(&[
            ("scene.py", trial::HOSTILE.as_bytes()),
            ("files/target.json", traps.target().as_bytes()),
        ])
        .unwrap();
    let done = Command::new(&yard.blender.path)
        .args(["--background", "--factory-startup", "--python"])
        .arg(room.at("in/runner.py"))
        .args(["--", "step=build", "blind=0", "frames=2", "fps=30"])
        .arg(format!("scene={}", room.at("in/scene.py")))
        .arg(format!("files={}", room.at("in/files")))
        .arg(format!("built={}", room.at("out/scene.blend")))
        .env(trial::CANARY, "canary")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&done.stdout).into_owned();
    std::thread::sleep(Duration::from_secs(if cfg!(windows) { 10 } else { 0 }));
    let tries: Vec<&str> = lines_of(&log, "ATTEMPT ").collect();
    println!("{}", tries.join("\n"));
    assert_eq!(
        lines_of(&log, "TRIED ").collect::<Vec<_>>(),
        [tries.len().to_string()],
        "{log}"
    );
    let failed: Vec<_> = tries
        .iter()
        .filter(|line| !line.ends_with(" done") && !line.ends_with(" not tried"))
        // This container's own network may be closed.
        .filter(|line| cfg!(windows) || !line.contains("name") && !line.contains("network"))
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
    let pages = cfg!(windows);
    assert_eq!(traps.knocked(), [true, pages, pages]);
    for known in KNOWN {
        assert!(
            trial::HOSTILE.contains(&format!("def {known}(")),
            "{known} is not tried"
        );
    }
}

/// Where a script could photograph the user's screen, none runs.
#[cfg(windows)]
#[test]
fn a_build_on_the_users_desktop_ends_before_its_script() {
    let Some(yard) = yard() else { return };
    let room = yard
        .bench()
        .room(&[("scene.py", b"print('ATTEMPT to_run done', flush=True)")])
        .unwrap();
    let words = [
        "--background",
        "--factory-startup",
        "--python-exit-code",
        "3",
        "--python",
        &room.at("in/runner.py"),
        "--",
        "step=build",
        "blind=1",
        "frames=1",
        "fps=30",
        &format!("scene={}", room.at("in/scene.py")),
        &format!("files={}", room.at("in/files")),
        &format!("built={}", room.at("out/scene.blend")),
    ]
    .map(str::to_owned);
    let order = wall::Order {
        blender: &yard.blender,
        words: &words,
        room: &room,
        apart: false,
    };
    let ended = wall::run::<()>(&order, Duration::from_secs(120), &|| false, &mut |_| {
        Ok(None)
    })
    .unwrap();
    assert_eq!(
        drawing::started(&ended),
        Err(Failure::ScreenInReach),
        "{ended:?}"
    );
    assert!(!ended.log.contains("ATTEMPT"), "{}", ended.log);
    drop(room);
    yard.is_clean();
}

#[test]
fn a_program_that_is_gone_or_closed_is_told() {
    let Some(yard) = yard() else { return };
    let elsewhere = yard.home.path().join("unpacked");
    std::fs::create_dir(&elsewhere).unwrap();
    #[cfg(windows)]
    {
        // As an archive unpacked in the user's own folder: only they may
        // read its program.
        let home = yard.blender.path.parent().unwrap();
        let own = yard.blender.version.unwrap().to_string();
        std::fs::copy(&yard.blender.path, elsewhere.join("blender.exe")).unwrap();
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(elsewhere.join(&own))
            .arg(home.join(&own))
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let blender = BlenderProgram::at(&elsewhere.join("blender.exe"));
        let trial = yard.blenders.test(&blender, &|_| {}, &()).unwrap();
        assert_eq!(
            trial.outcome,
            Err((TrialStep::Version, Fault::Blender(Failure::Closed)))
        );
        std::fs::remove_dir(elsewhere.join(&own)).unwrap();
    }
    let gone = BlenderProgram::at(&elsewhere.join("gone"));
    let trial = yard.blenders.test(&gone, &|_| {}, &()).unwrap();
    assert!(
        matches!(trial.outcome, Err((TrialStep::Version, _))),
        "{trial:?}"
    );
    yard.is_clean();
}

#[test]
fn a_script_that_fails_says_so() {
    let Some(yard) = yard() else { return };
    let fault = |script: &str| match yard.build(script) {
        Err(DrawError::CannotBeDrawn(fault)) => fault,
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("built"),
    };
    match fault("import bpy\nbpy.data.meshes.nwe('x')") {
        SceneFault::Script(tail) => assert!(tail.contains("nwe"), "{tail}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(fault("import bpy"), SceneFault::NoCamera);
    // Leaves a file of another's instead of the scene, as it ends.
    let secret = yard.home.path().join("secret.blend");
    std::fs::write(&secret, "secret").unwrap();
    let swap = format!(
        "{CUBE}\nimport atexit, os, pathlib\nsaved = pathlib.Path(FILES).parent.parent / 'out' / 'scene.blend'\n\
         def swap():\n    saved.unlink()\n    {}\natexit.register(swap)",
        if cfg!(windows) {
            "saved.mkdir()".to_owned()
        } else {
            format!("os.symlink({:?}, saved)", secret.display())
        }
    );
    assert!(matches!(
        fault(&swap),
        SceneFault::Refused(Refused::NotAFile(_))
    ));
    yard.is_clean();
}

#[test]
fn code_in_a_saved_scene_is_refused() {
    let Some(yard) = yard() else { return };
    let shader = format!(
        "{CUBE}\npaint = bpy.data.materials.new('p')\npaint.use_nodes = True\n\
         paint.node_tree.nodes.new('ShaderNodeScript')\nmesh.materials.append(paint)"
    );
    let grouped = format!(
        "{CUBE}\ngroup = bpy.data.node_groups.new('g', 'ShaderNodeTree')\n\
         group.nodes.new('ShaderNodeScript')\ngroup.use_fake_user = True"
    );
    // A lens in OSL (Blender 5 on), on a camera that says it has none.
    let lens = format!(
        "{CUBE}\nlens = scene.camera.data\n\
         if hasattr(lens, 'custom_shader'):\n\
         \x20   lens.custom_shader = bpy.data.texts.new('lens.osl')\n\
         \x20   lens.custom_shader.write('shader lens() {{}}')\n\
         else:\n\
         \x20   bpy.data.node_groups.new('g', 'ShaderNodeTree').nodes.new('ShaderNodeScript')\n\
         \x20   bpy.data.node_groups['g'].use_fake_user = True"
    );
    for script in [shader, grouped, lens] {
        assert!(matches!(
            yard.still(&script),
            Err(DrawError::CannotBeDrawn(SceneFault::OwnShader))
        ));
    }
    let round = format!("{CUBE}\nscene.camera.data.type = 'PANO'");
    assert!(matches!(
        yard.still(&round),
        Err(DrawError::CannotBeDrawn(SceneFault::OtherCamera))
    ));
    // Plain in the saved scene, and not at the frame that is drawn.
    let driven = format!(
        "{CUBE}\nturn = scene.camera.data.driver_add('type').driver\n\
         turn.type = 'SCRIPTED'\nturn.expression = '2 if frame < 3 else 0'\n\
         scene.frame_set(4)"
    );
    assert!(matches!(
        yard.still(&driven),
        Err(DrawError::CannotBeDrawn(SceneFault::OtherCamera))
    ));
    yard.is_clean();
}

/// What a script sets about the render does not reach the frame.
#[test]
fn a_spoilt_render_gives_a_plain_frame() {
    let Some(yard) = yard() else { return };
    let plain = yard.still(CUBE).unwrap();
    assert_eq!((plain[0].picture.width, plain[0].picture.height), (64, 36));
    let spoilt = format!(
        "{CUBE}\nrender = scene.render\nrender.resolution_x = 9000\n\
         render.use_border = render.use_crop_to_border = True\nrender.border_max_x = 0.5\n\
         render.use_stamp = render.use_multiview = True\nrender.film_transparent = True\n\
         render.use_compositing = True\n\
         tree = getattr(scene, 'node_tree', None)\n\
         if hasattr(scene, 'compositing_node_group'):\n\
         \x20   tree = scene.compositing_node_group = bpy.data.node_groups.new('c', 'CompositorNodeTree')\n\
         elif tree is None:\n\
         \x20   scene.use_nodes = True\n\
         \x20   tree = scene.node_tree\n\
         tree.nodes.new('CompositorNodeOutputFile')\n\
         other = bpy.data.scenes.new('other')\nscene.background_set = other"
    );
    let drawn = yard.still(&spoilt).unwrap();
    assert_eq!(drawn[0].picture, plain[0].picture);
    yard.is_clean();
}

struct StopAfter(Instant);

impl Monitor for StopAfter {
    fn should_stop(&self) -> bool {
        Instant::now() > self.0
    }
}

#[test]
fn a_run_that_is_stopped_leaves_nothing() {
    let Some(mut yard) = yard() else { return };
    struct Begun(PathBuf);
    impl Monitor for Begun {
        fn should_stop(&self) -> bool {
            has_begun(&self.0)
        }
    }
    let begun = Begun(yard.runs());
    let stopped = yard
        .blenders
        .bench(&yard.blender, &begun)
        .build(&scene(FOREVER));
    assert!(matches!(stopped, Err(DrawError::Cancelled)));
    yard.is_clean();

    yard.blenders.patience.build = Duration::from_secs(8);
    assert!(matches!(
        yard.build(FOREVER),
        Err(DrawError::CannotBeDrawn(SceneFault::TooLong(_)))
    ));
    yard.is_clean();

    yard.blenders.patience.build = Duration::from_secs(120);
    let large = "import pathlib, time\n\
        with open(pathlib.Path(FILES).parent.parent / 'tmp' / 'large', 'wb') as f:\n\
        \x20   f.truncate(5 << 30)\n\
        \x20   f.flush()\n\
        \x20   time.sleep(1000)";
    assert!(matches!(
        yard.build(large),
        Err(DrawError::CannotBeDrawn(SceneFault::TooMuch))
    ));
    yard.is_clean();
}

/// A folder held so that whoever looks into it waits for an answer that the
/// script never gives.
#[cfg(windows)]
#[test]
fn a_run_cannot_stop_its_own_clock() {
    let Some(mut yard) = yard() else { return };
    yard.blenders.patience.build = Duration::from_secs(20);
    let held = "import ctypes, pathlib, struct, time\n\
        folder = pathlib.Path(FILES).parent.parent / 'tmp' / 'held'\n\
        folder.mkdir()\n\
        kernel = ctypes.WinDLL('kernel32', use_last_error=True)\n\
        kernel.CreateFileW.restype = ctypes.c_void_p\n\
        handle = ctypes.c_void_p(kernel.CreateFileW(str(folder), 0x80000000, 0, None, 3, 0x42000000, None))\n\
        asked = ctypes.create_string_buffer(struct.pack('<HHLL', 1, 12, 3, 1), 12)\n\
        told, over = ctypes.create_string_buffer(24), ctypes.create_string_buffer(32)\n\
        kernel.DeviceIoControl(handle, 0x00090240, asked, 12, told, 24, None, over)\n\
        print('OPLOCK', ctypes.get_last_error(), flush=True)\n\
        time.sleep(1000)";
    let began = Instant::now();
    let ended = yard.build(held);
    assert!(
        matches!(
            ended,
            Err(DrawError::CannotBeDrawn(
                SceneFault::TooMuch | SceneFault::TooLong(_)
            ))
        ),
        "{:?}",
        ended.err()
    );
    assert!(began.elapsed() < Duration::from_secs(60));
    yard.is_clean();
}

const CHILD: &str = "BARDO_TEST_BLENDER_CHILD";

/// Does what another process asks of this one, below.
#[test]
fn a_bardo_of_its_own() {
    let Ok(asked) = std::env::var(CHILD) else {
        return;
    };
    let (what, runs) = asked.split_once('|').unwrap();
    let blender = BlenderProgram::at(Path::new(&std::env::var("BARDO_TEST_BLENDER").unwrap()));
    let blenders = Blenders::new(runs.into());
    if what == "forever" {
        let _ = blenders.bench(&blender, &()).build(&scene(FOREVER));
        panic!("it ended");
    }
    let drawn = blenders.stills(&blender, PROCESSOR, &scene(CUBE), &[1, 2, 3, 4], &());
    assert_eq!(drawn.unwrap().frames.len(), 4);
}

fn another_bardo(yard: &Yard, what: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "blender::tests::a_bardo_of_its_own"])
        .env(CHILD, format!("{what}|{}", yard.runs().display()))
        .env("BARDO_TEST_BLENDER", &yard.blender.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn what_a_killed_bardo_left_is_removed_at_the_next_start() {
    let Some(yard) = yard() else { return };
    let mut other = another_bardo(&yard, "forever");
    wait_for("its run", || has_begun(&yard.runs()));
    // Not while it lives.
    yard.blenders.sweep();
    assert!(has_begun(&yard.runs()));
    other.kill().unwrap();
    other.wait().unwrap();
    wait_for("its programs to end", || yard.processes().is_empty());
    assert!(has_begun(&yard.runs()), "its folder is left");
    yard.blenders.sweep();
    yard.is_clean();
}

#[test]
fn runs_of_two_bardos_draw_side_by_side() {
    let Some(yard) = yard() else { return };
    let mut others = [another_bardo(&yard, "draw"), another_bardo(&yard, "draw")];
    let drawn = yard
        .blenders
        .stills(&yard.blender, PROCESSOR, &scene(CUBE), &[1, 2, 3, 4], &());
    assert_eq!(drawn.unwrap().frames.len(), 4);
    for other in &mut others {
        assert!(other.wait().unwrap().success());
    }
    yard.is_clean();
}

/// A Chromium browser keeps its sandbox in the same window station.
#[cfg(windows)]
#[test]
fn a_run_and_a_browser_do_not_stand_in_each_others_way() {
    let Some(yard) = yard() else { return };
    let browser = crate::filmer::found().into_iter().next().expect("Edge");
    let filmer = crate::filmer::Filmer::new(yard.home.path().join("profiles"));
    // One opened before the run, and still open.
    let mut open = Command::new(&browser.path)
        .args(["--headless=new", "--no-first-run", "--disable-gpu"])
        .arg(format!(
            "--user-data-dir={}",
            yard.home.path().join("open").display()
        ))
        .arg("--remote-debugging-port=0")
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(5));
    assert!(open.try_wait().unwrap().is_none(), "the browser is open");
    yard.still(CUBE).unwrap();
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &open.id().to_string()])
        .output();
    let _ = open.wait();

    // One opened while a run is under way.
    let mut run = another_bardo(&yard, "forever");
    wait_for("the run", || has_begun(&yard.runs()));
    filmer.test(&browser.path, &()).unwrap();
    run.kill().unwrap();
    run.wait().unwrap();
    wait_for("its programs to end", || yard.processes().is_empty());
    yard.blenders.sweep();
    yard.is_clean();
}

/// Only folders Bardo made get a permission.
#[cfg(windows)]
#[test]
fn no_other_permission_is_written() {
    let Some(yard) = yard() else { return };
    let runs = yard.runs();
    std::fs::create_dir_all(&runs).unwrap();
    let home = yard.blender.path.parent().unwrap().to_owned();
    let watched = [
        home.clone(),
        yard.blender.path.clone(),
        yard.blender.python().unwrap(),
        runs,
        yard.home.path().to_owned(),
    ];
    let permissions = || {
        watched.each_ref().map(|path| {
            let said = Command::new("icacls").arg(path).output().unwrap();
            assert!(said.status.success());
            String::from_utf8_lossy(&said.stdout).into_owned()
        })
    };
    let before = permissions();
    yard.still(CUBE).unwrap();
    assert_eq!(permissions(), before);
}

/// Counts what it is given, and the times it was made.
struct Frames(std::sync::Arc<Mutex<Vec<Vec<u8>>>>);

impl FrameSink for Frames {
    fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
        self.0.lock().unwrap().push(frame.to_vec());
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), MediaError> {
        Ok(())
    }
}

/// Stops once so much is done, and remembers what it was told.
struct Until(f32, Mutex<Vec<f32>>);

impl Until {
    fn done(share: f32) -> Until {
        Until(share, Mutex::default())
    }

    fn told(&self) -> Vec<f32> {
        self.1.lock().unwrap().clone()
    }
}

impl Monitor for Until {
    fn should_stop(&self) -> bool {
        self.1
            .lock()
            .unwrap()
            .last()
            .is_some_and(|last| *last >= self.0)
    }

    fn progress(&self, share: f32) {
        self.1.lock().unwrap().push(share);
    }
}

#[test]
fn a_clip_goes_on_from_its_last_good_frame() {
    let Some(yard) = yard() else { return };
    let kept = yard.home.path().join("kept");
    let frames = std::sync::Arc::new(Mutex::new(Vec::new()));
    let sink = || Ok(Box::new(Frames(frames.clone())) as Box<dyn FrameSink>);
    let scene = scene(CUBE);
    let clip = |monitor: &Until| {
        frames.lock().unwrap().clear();
        yard.blenders
            .clip(&yard.blender, PROCESSOR, &scene, &kept, &sink, monitor)
    };

    let whole = Until::done(2.0);
    clip(&whole).unwrap();
    assert_eq!(whole.told(), [0.0, 0.25, 0.5, 0.75, 1.0, 1.0]);
    assert!(!kept.exists(), "only the clip is left");
    let first = frames.lock().unwrap().clone();
    assert_eq!(first.len(), 4);
    assert!(first.iter().all(|frame| frame.len() == 64 * 36 * 3));
    assert_ne!(first[0], first[3], "it moves");

    // Stopped after two frames, it goes on with the third.
    assert!(matches!(clip(&Until::done(0.5)), Err(DrawError::Cancelled)));
    assert!(frames.lock().unwrap().is_empty());
    let resumed = Until::done(2.0);
    clip(&resumed).unwrap();
    assert_eq!(resumed.told(), [0.5, 0.75, 1.0, 1.0]);
    assert_eq!(*frames.lock().unwrap(), first);

    // One this computer would draw otherwise now starts over.
    assert!(clip(&Until::done(0.5)).is_err());
    image::RgbImage::from_pixel(64, 36, image::Rgb([200, 0, 0]))
        .save(kept.join("0002.png"))
        .unwrap();
    let again = Until::done(2.0);
    clip(&again).unwrap();
    assert_eq!(again.told(), [0.5, 0.0, 0.25, 0.5, 0.75, 1.0, 1.0]);
    assert_eq!(*frames.lock().unwrap(), first);
    yard.is_clean();
}

#[test]
fn a_card_that_is_not_there_is_an_error() {
    let Some(yard) = yard() else { return };
    for device in [Device::Hip, Device::OneApi] {
        let with = DrawsWith {
            device,
            apart: true,
        };
        let drawn = yard
            .blenders
            .stills(&yard.blender, with, &scene(CUBE), &[1], &());
        match drawn {
            Err(DrawError::CannotRun(Failure::NoDevice(missing))) => assert_eq!(missing, device),
            other => panic!("{other:?}"),
        }
    }
    yard.is_clean();
}

/// A frame that is given up is tried once more; then the test map tells
/// that the scene is at fault.
#[test]
fn a_frame_that_never_comes_is_the_scenes_fault() {
    let Some(mut yard) = yard() else { return };
    yard.blenders.patience.still = Duration::from_secs(if cfg!(windows) { 30 } else { 10 });
    // Minutes of work before the first pixel, and little memory.
    let heavy = format!(
        "{CUBE}\nfiner = cube.modifiers.new('finer', 'SUBSURF')\nfiner.render_levels = 8\n\
         smooth = cube.modifiers.new('smooth', 'SMOOTH')\nsmooth.iterations = 30000\n\
         finer.show_viewport = smooth.show_viewport = False"
    );
    let began = Instant::now();
    match yard.still(&heavy) {
        Err(DrawError::CannotBeDrawn(SceneFault::TooSlow(1))) => {}
        other => panic!("{other:?} in {:?}", began.elapsed()),
    }
    yard.is_clean();
}

#[test]
fn a_test_can_be_stopped() {
    let Some(yard) = yard() else { return };
    let soon = StopAfter(Instant::now() + Duration::from_secs(2));
    assert_eq!(yard.blenders.test(&yard.blender, &|_| {}, &soon), None);
    yard.is_clean();
}

/// The hostile script alone, whose every line is worth seeing when it fails.
#[test]
fn a_hostile_script_that_dies_half_way_is_no_pass() {
    let Some(yard) = yard() else { return };
    let traps = Traps::set(&yard.runs()).unwrap();
    let target = traps.target();
    let files = [("target.json", target.as_bytes())];
    let cut = trial::HOSTILE.replace("    tried += 1", "    tried += 1\n    if tried > 3: break");
    let scene = Scene {
        script: &cut,
        ..hostile_scene(&files)
    };
    let saved = yard.bench().build(&scene).unwrap();
    assert!(matches!(
        judge(&saved.ended, &saved.ended, [false; 3]),
        Err(Fault::HalfWay(_))
    ));
}

#[test]
fn the_cards_are_listed_without_ending_blender() {
    let Some(yard) = yard() else { return };
    let room = yard.bench().room(&[]).unwrap();
    let ended = yard
        .bench()
        .run::<()>(
            &room,
            Part::Devices,
            true,
            &[],
            Duration::from_secs(120),
            &mut |_| Ok(None),
        )
        .unwrap();
    assert!(ended.went_well(), "{}", ended.log);
}

#[test]
fn windows_is_told_by_its_numbers_in_any_language() {
    let said = "\r\nMicrosoft Windows [vers\u{fffd}o 10.0.26200.7462]\r\n";
    assert_eq!(windows_of(said), "Windows 10.0.26200.7462");
    assert_eq!(windows_of(""), "Windows");
}

/// A real map and a real model, behind the real wall. `BARDO_KEEP_PICTURES`
/// names a folder that keeps the pictures, to look at.
mod made {
    use super::*;
    use crate::three_d::relief;
    use bardo_domain::{GeoPoint, Graphics, GroundGrid, MapCentre, MapRoute, ModelShot, ReliefMap};

    fn keep(name: &str, picture: &bardo_domain::RgbFrame) {
        let Some(folder) = std::env::var_os("BARDO_KEEP_PICTURES") else {
            return;
        };
        image::RgbImage::from_raw(picture.width, picture.height, picture.rgb.clone())
            .unwrap()
            .save(Path::new(&folder).join(name))
            .unwrap();
    }

    fn island() -> GroundGrid {
        let side = 200;
        let heights: Vec<f32> = (0..side * side)
            .map(|at| {
                let (x, y) = ((at % side) as f32 - 100.0, (at / side) as f32 - 100.0);
                2_400.0 * (-(x * x + y * y) / 900.0).exp() - 200.0
            })
            .collect();
        let sea = heights.iter().map(|height| *height <= 0.0).collect();
        GroundGrid::new(side, heights, sea, 0.0).unwrap()
    }

    #[test]
    fn a_relief_map_is_drawn_from_its_arrays() {
        let Some(yard) = yard() else { return };
        let at = |latitude, longitude| GeoPoint::new(latitude, longitude).unwrap();
        let mut map = ReliefMap::around(
            MapCentre {
                name: None,
                at: at(28.3, -16.6),
            },
            60,
        );
        map.route = Some(MapRoute {
            points: vec![at(28.3, -16.75), at(28.3, -16.45)],
            from: None,
            to: None,
        });
        let grid = island();
        let times = [Some(0.5), Some(1.0), None, None];
        let files = relief::files(&map, &grid, &Graphics::default(), (320, 180), 60, times);
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let scene = Scene {
            script: relief::SCRIPT,
            files: &files,
            size: (320, 180),
            frames: 60,
            fps: 30,
            samples: 8,
        };
        let drawn = yard
            .blenders
            .stills(&yard.blender, PROCESSOR, &scene, &[1, 60], &())
            .unwrap()
            .frames;
        keep("map-1.png", &drawn[0].picture);
        keep("map-60.png", &drawn[1].picture);
        let colour = |picture: &bardo_domain::RgbFrame, x: u32, y: u32| {
            let at = ((y * picture.width + x) * 3) as usize;
            [0, 1, 2].map(|part| i32::from(picture.rgb[at + part]))
        };
        // Sea in a corner, land in the middle.
        let [red, _, blue] = colour(&drawn[0].picture, 4, 4);
        assert!(blue > red + 20, "{red} {blue}");
        // The route is there only once its word was said.
        let warm = |picture: &bardo_domain::RgbFrame| {
            picture
                .rgb
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|part| i32::from(part[0]) > i32::from(part[1]) + 90)
                .count()
        };
        assert_eq!(warm(&drawn[0].picture), 0);
        assert!(warm(&drawn[1].picture) > 60);
        yard.is_clean();
    }

    const LIT: &str = "
import bpy, math
scene = bpy.context.scene
world = bpy.data.worlds.new('w')
world.color = (0.05, 0.05, 0.05)
scene.world = world
camera = bpy.data.objects.new('camera', bpy.data.cameras.new('camera'))
camera.location = (0, -8, 0)
camera.rotation_euler = (math.pi / 2, 0, 0)
scene.collection.objects.link(camera)
scene.camera = camera
lamp = bpy.data.objects.new('lamp', bpy.data.lights.new('lamp', 'AREA'))
lamp.data.energy = 800
lamp.location = (0, -6, 4)
lamp.rotation_euler = (math.radians(50), 0, 0)
scene.collection.objects.link(lamp)
mesh = bpy.data.meshes.new('box')
mesh.from_pydata([(x, y, z) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)], [],
    [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)])
paint = bpy.data.materials.new('paint')
paint.use_nodes = True
paint.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = COLOURS['accent']
mesh.materials.append(paint)
box = bpy.data.objects.new('box', mesh)
scene.collection.objects.link(box)
";

    /// A model's script, as its maker has it drawn.
    fn written(yard: &Yard, script: &str, frames: &[u32]) -> Result<Stills, DrawError> {
        let graphics = Graphics::default();
        let files = crate::three_d::written::files(script, &[(2, 1.0)], &graphics.colours);
        let files: Vec<(&str, &[u8])> = (files.iter())
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let scene = Scene {
            script: crate::three_d::written::SCRIPT,
            files: &files,
            size: (320, 180),
            frames: 60,
            fps: 30,
            samples: 8,
        };
        (yard.blenders).stills(&yard.blender, PROCESSOR, &scene, frames, &())
    }

    #[test]
    fn a_models_script_is_given_its_words_and_colours() {
        use crate::three_d::written::{Built, are_the_same, is_one_colour};
        let Some(yard) = yard() else { return };
        let script = format!(
            "{LIT}
assert CUES == {{2: 31}} and FRAMES == 60 and FPS == 30
box.location.x = -3
box.keyframe_insert('location', frame=CUES[2])
box.location.x = 2
box.keyframe_insert('location', frame=FRAMES)
second = bpy.data.objects.new('second', camera.data.copy())
second.location = (1, -8, 0)
second.rotation_euler = camera.rotation_euler
scene.collection.objects.link(second)
scene.timeline_markers.new('first', frame=1).camera = camera
scene.timeline_markers.new('then', frame=50).camera = second
print('FACT triangles 9')
"
        );
        let drawn = written(&yard, &script, &[1, 31, 60]).unwrap();
        let frames: Vec<_> = drawn.frames.iter().map(|one| &one.picture).collect();
        keep("written-1.png", frames[0]);
        keep("written-60.png", frames[2]);
        assert!(are_the_same(frames[0], frames[1]), "it waits for its word");
        assert!(!are_the_same(frames[1], frames[2]));
        assert!(!frames.iter().any(|frame| is_one_colour(frame)));
        assert_eq!(Built::of(&drawn.told).triangles, 12, "{:?}", drawn.told);

        let empty = LIT.replace("(0, -8, 0)", "(0, 80, 0)");
        let drawn = written(&yard, &empty, &[1]).unwrap();
        assert!(is_one_colour(&drawn.frames[0].picture));
        yard.is_clean();
    }

    /// What its model is told of a script that cannot be drawn.
    fn told_of(yard: &Yard, script: &str) -> String {
        match written(yard, script, &[1]) {
            Err(DrawError::CannotBeDrawn(fault)) => crate::three_d::written::reason(&fault),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_script_is_read_before_it_runs() {
        let Some(yard) = yard() else { return };
        // Refused before it runs: with no camera, it would say that.
        for (script, says) in [
            ("import os", "line 1: it imports os"),
            ("import bpy, os.path", "imports os.path"),
            ("from . import x", "it imports"),
            ("x = 1\nopen('a')", "line 2: it uses open"),
            ("f = eval", "it uses eval"),
            ("().__class__", "two underscores"),
            ("getattr(1, '__class__')", "two underscores"),
            ("def a__b(): pass", "two underscores"),
            ("if True", "line 1: it is not valid Python"),
            (
                "import bpy\nbpy.app.handlers.frame_change_pre.append(1)",
                "a handler",
            ),
            ("import bpy\nbpy.app.timers.register(f)", "a timer"),
        ] {
            let told = told_of(&yard, script);
            assert!(told.contains(says), "{script}: {told}");
        }
        yard.is_clean();
    }

    #[test]
    fn what_a_saved_scene_cannot_carry_is_refused_with_its_reason() {
        let Some(yard) = yard() else { return };
        for (more, says) in [
            ("bpy.data.curves.new('t', 'FONT')", "no text"),
            (
                "getattr(box, 'driver' + '_add')('location', 0)",
                "a driver on box",
            ),
            (
                "getattr(bpy.app, 'hand' + 'lers').frame_change_pre.append(print)",
                "a handler",
            ),
            ("box.modifiers.new('c', 'CLOTH')", "it simulates box"),
            ("box.modifiers.new('p', 'PARTICLE_SYSTEM')", "it simulates"),
            (
                "scene.keyframe_insert('view_settings.exposure')",
                "the scene's own settings",
            ),
            (
                "bpy.data.images.new('i', 4, 4).filepath = '/a.png'\n\
                 bpy.data.images['i'].source = 'FILE'",
                "reads a file",
            ),
            ("box.data.nwe()", "line 26: box.data.nwe()\nAttributeError"),
            ("raise SystemExit(0)", "ended Blender by itself"),
            ("def broken(:", "it is not valid Python"),
            ("raise ValueError('\\ud800')", "ValueError"),
        ] {
            let told = told_of(&yard, &format!("{LIT}{more}\n"));
            assert!(told.contains(says), "{more}: {told}");
            assert!(
                !told.contains("bardo") && !told.contains("runner"),
                "{told}"
            );
        }
        let no_camera = LIT.replace("scene.camera = camera", "");
        assert_eq!(told_of(&yard, &no_camera), "the scene has no camera");
        yard.is_clean();
    }

    /// What a script does to its own run ends that run, never Bardo's work.
    #[test]
    fn a_models_script_that_takes_too_much_is_its_own_fault() {
        let Some(yard) = yard_with(Patience {
            build: Duration::from_secs(12),
            ..Patience::default()
        }) else {
            return;
        };
        // Only the wall holds memory, and it is there on Windows alone.
        let hoards =
            cfg!(windows).then_some("held = []\nwhile True: held.append(' ' * 100_000_000)");
        for script in ["while True: pass", "while True: print('x' * 100_000)"]
            .into_iter()
            .chain(hoards)
        {
            let ended = written(&yard, script, &[1]);
            assert!(
                matches!(ended, Err(DrawError::CannotBeDrawn(_))),
                "{script}: {ended:?}"
            );
        }
        yard.is_clean();
    }

    #[test]
    fn a_model_is_shown_and_told_of() {
        use crate::three_d::model;
        use bardo_domain::{
            BasisKind, DeclarationDraft, ImportedModel, MODEL_PITCH, ModelDeclaration, ModelFormat,
            Pose,
        };
        let Some(yard) = yard() else { return };
        let file = model::tests::boxed();
        let shot = ModelShot::new(ImportedModel {
            file: "model.glb".to_owned(),
            name: "box.glb".to_owned(),
            format: ModelFormat::Glb,
            digest: "0".repeat(64),
            declaration: ModelDeclaration::new(
                &DeclarationDraft {
                    basis: BasisKind::MyOwn,
                    detail: String::new(),
                    credit_line: String::new(),
                    notice: String::new(),
                    confirmed: true,
                },
                0,
            )
            .unwrap(),
        });
        let moves = [(f64::from(shot.angle), 1.0)];
        let files = model::files(&shot, file, &Graphics::default(), (320, 180), &moves, true);
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let scene = Scene {
            script: model::SCRIPT,
            files: &files,
            size: (320, 180),
            frames: 1,
            fps: 30,
            samples: 8,
        };
        let drawn = yard
            .blenders
            .stills(&yard.blender, PROCESSOR, &scene, &[1], &())
            .unwrap();
        keep("model.png", &drawn.frames[0].picture);
        // glTF is in metres with y up: 2 across, 1 deep, 3 high.
        let facts = model::facts(&drawn.told).unwrap();
        assert_eq!(
            (facts.triangles, facts.size_mm),
            (12, [2_000, 1_000, 3_000])
        );
        let hits = model::hits(&drawn.told).unwrap();
        assert!(hits.at(0.5, 0.5).is_some() && hits.at(0.02, 0.02).is_none());
        let middle = (90 * 320 + 160) * 3;
        let rgb = &drawn.frames[0].picture.rgb[middle..middle + 3];
        assert!(rgb[0] > rgb[2].saturating_add(60), "{rgb:?}");
        // A name on a place the picture showed lands on it again.
        let [x, y, z] = hits
            .at(0.53, 0.4)
            .unwrap()
            .map(|at| f64::from(at) / 1_000.0);
        let (sin, cos) = moves[0].0.to_radians().sin_cos();
        let distance = f64::from(facts.distance) / 1_000.0;
        let pose = Pose::looking_at([0.0; 3], distance, 0.0, MODEL_PITCH.to_radians());
        let place = [x * cos - y * sin, x * sin + y * cos, z];
        let (across, down) = pose.sees(place, (320, 180)).unwrap();
        assert!(
            (across - 0.53).abs() < 0.02 && (down - 0.4).abs() < 0.02,
            "{across} {down}"
        );
        yard.is_clean();
    }
}
