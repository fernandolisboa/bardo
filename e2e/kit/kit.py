"""The manual regression's hardware kit (docs/spec/ai-qa.md, issue #543).

    kit.py run        the measurements on the graphics card (item M03)
    kit.py take       the person's own recordings, in my-take (M22)
    kit.py portrait   a narrator's look moved by that recording (M23)
    kit.py check      only: is every file of the kit here

`run.cmd`, `take.cmd` and `portrait.cmd` start it with the Python in the kit.
Every measurement runs whatever happened to the one before it. Nothing is
sent: the numbers go in one zip on the desktop. That zip holds pictures only
of the kit's own test files; what is made from the person's recordings and
look stays in the kit's `results` folder.

KIT_QUICK=1 does each measurement on as little as it accepts: the workflow
that builds the kit tries it so, on a runner with no graphics card.
"""

import contextlib
import json
import os
import platform
import re
import shutil
import statistics
import subprocess as sp
import sys
import threading
import time
import zipfile
from pathlib import Path

# The release the kit is published in. What is published never changes: a
# new kit takes the next number (.github/workflows/hardware-kit.yml).
KIT = "hardware-kit-1"

HERE = Path(__file__).resolve().parent
WINDOWS = os.name == "nt"
EXE = ".exe" if WINDOWS else ""
QUICK = os.environ.get("KIT_QUICK") == "1"
# GitHub takes a zip of up to 25 MB in a comment.
REPORT_BYTES = 24_000_000
VIDEOS = {".mp4", ".mov", ".m4v", ".mkv", ".webm", ".avi", ".3gp"}
PICTURES = {".jpg", ".jpeg", ".png", ".webp", ".bmp"}
CUTOUT = "birefnet_lite_768x768"
TAKE_SECONDS = 30

FFMPEG = Path("bin/ffmpeg") / f"ffmpeg{EXE}"
FFPROBE = Path("bin/ffmpeg") / f"ffprobe{EXE}"


def program(name):
    """A probe in the folder it shares with nothing but its own DLLs."""
    return Path("bin") / name / f"{name}{EXE}"


# The programs that run ONNX Runtime.
ONNX = ["vision-probe", "cutout-probe", "liveportrait-probe", "depth-motion-probe"]

NEEDED = [
    FFMPEG,
    FFPROBE,
    *(
        program(name)
        for name in [
            "measure",
            "preview_probe",
            "vision-probe",
            "cutout-probe",
            "liveportrait-probe",
            "motion-guide-probe",
            "depth-motion-probe",
        ]
    ),
    Path("guide/bench.py"),
    Path("guide/scenes/starter.json"),
    Path("models/vision/face_detector.onnx"),
    Path("models/vision/video_depth_anything_small_32x504x280.onnx"),
    Path(f"models/cutout/{CUTOUT}.onnx"),
    Path("models/cutout/models.toml"),
    Path("models/liveportrait/warping_module.onnx"),
    Path("models/liveportrait/warping_module_gridsample.onnx"),
    Path("models/liveportrait/warping_module_fp16.onnx"),
    Path("models/liveportrait/spade_generator.onnx"),
    Path("models/liveportrait/spade_generator_fp16.onnx"),
    Path("media/takes/take-head-30s.mp4"),
    Path("media/takes/take-head-20s.mp4"),
    Path("media/looks/mona-lisa.jpg"),
    Path("media/photos/box-1.jpg"),
    Path("media/stills/photo-iceland.jpg"),
]
if WINDOWS:
    # Without its own, a program would take the older one Windows has.
    NEEDED += [program(name).with_name("DirectML.dll") for name in ONNX]
    NEEDED += [Path("guide/d3d11/film.exe"), Path("guide/cpu/film.exe")]


def powershell(script, timeout=60):
    """What a PowerShell line prints; empty when it cannot run."""
    if not WINDOWS:
        return ""
    try:
        done = sp.run(
            ["powershell", "-NoProfile", "-NonInteractive", "-Command",
             "[Console]::OutputEncoding = [Text.Encoding]::UTF8; " + script],
            capture_output=True, timeout=timeout, stdin=sp.DEVNULL,
        )
    except (OSError, sp.TimeoutExpired):
        return ""
    return done.stdout.decode("utf-8", "replace").strip()


def end(process):
    """Ends a process this kit started, and what that one started."""
    if WINDOWS:
        sp.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True)
    else:
        process.kill()
    process.wait()


class GraphicsMemory:
    """Follows the card's memory in use, once a second, for the whole run.

    `nvidia-smi` where the driver brings it; else Windows' own counters,
    read by class so that their names do not depend on Windows' language.
    """

    SMI = ["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"]
    COUNTERS = (
        "while ($true) { $m = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUAdapterMemory"
        " | Measure-Object -Property DedicatedUsage -Maximum;"
        " [Console]::WriteLine([math]::Round($m.Maximum / 1MB)); Start-Sleep 1 }"
    )

    def __init__(self):
        self.readings, self.process, self.source = [], None, None
        self.stopped = threading.Event()
        if self._ask():
            self.source = "nvidia-smi"
            threading.Thread(target=self._follow, daemon=True).start()
        elif WINDOWS:
            self.process = sp.Popen(
                ["powershell", "-NoProfile", "-NonInteractive", "-Command", self.COUNTERS],
                stdout=sp.PIPE, stderr=sp.DEVNULL, stdin=sp.DEVNULL, text=True,
            )
            threading.Thread(target=self._read, daemon=True).start()
            # PowerShell and its first question take a while.
            for _ in range(20):
                if self.readings:
                    self.source = "Windows' counters"
                    break
                time.sleep(1)
            else:
                self.stop()

    def _ask(self):
        """One reading by `nvidia-smi`, a process of its own each time: what
        it prints on a pipe while it runs may wait in a buffer."""
        try:
            out = sp.run(self.SMI, capture_output=True, text=True, timeout=10, stdin=sp.DEVNULL).stdout
            self._note(max(float(line) for line in out.split()))
        except (OSError, ValueError, sp.TimeoutExpired):
            return False
        return True

    def _follow(self):
        while not self.stopped.wait(1):
            self._ask()

    def _read(self):
        for line in self.process.stdout:
            with contextlib.suppress(ValueError):
                self._note(float(line.strip()))

    def _note(self, mb):
        self.readings.append((time.monotonic(), mb))

    def peak_gb(self, since):
        """The most in use since then, everything on the card included."""
        inside = [mb for at, mb in list(self.readings) if at >= since]
        return round(max(inside) / 1024, 2) if inside else None

    def stop(self):
        self.stopped.set()
        if self.process:
            end(self.process)
            self.process = None


@contextlib.contextmanager
def awake():
    """Keeps Windows from sleeping or turning the screen off meanwhile."""
    if not WINDOWS:
        yield
        return
    import ctypes

    state = ctypes.windll.kernel32.SetThreadExecutionState
    state(0x80000000 | 0x1 | 0x2)
    try:
        yield
    finally:
        state(0x80000000)


class Failed(Exception):
    """A measurement that did not end well; the others go on."""


class Kit:
    """One run: its folders, its log and its lines of the summary."""

    def __init__(self, name):
        self.name = name
        self.results = Path("results") / name
        shutil.rmtree(self.results, ignore_errors=True)
        # A video of the last run may still be open in a player.
        again = 2
        while self.results.exists():
            self.results = Path("results") / f"{name}-{again}"
            shutil.rmtree(self.results, ignore_errors=True)
            again += 1
        # Goes in the zip; `made` is what stays on this computer.
        self.report = self.results / "report"
        self.made = self.results / "made"
        self.report.mkdir(parents=True)
        self.made.mkdir()
        self.memory = GraphicsMemory()
        self.steps, self.lines = [], []
        self.log = None
        # What the last program printed, even when it failed.
        self.said = ""
        # The person's own files, whose names stay out of the report.
        self.inputs = []
        self.env = dict(
            os.environ,
            BARDO_FFMPEG_DIR=str((HERE / FFMPEG).parent),
            BARDO_MODELS_DIR=str(HERE / "models/vision"),
            FFMPEG=str(HERE / FFMPEG),
            PYTHONIOENCODING="utf-8",
        )

    def command(self, *parts, minutes=20):
        """Runs one program from the kit's folder; what it printed.

        Paths are given from that folder, so no report says where it is.
        """
        parts = [str(part) for part in parts]
        self.log.write(f"\n> {' '.join(parts)}\n")
        self.log.flush()
        # A path with a folder is looked up from here, not from PATH.
        parts[0] = str(HERE / parts[0]) if (HERE / parts[0]).exists() else parts[0]
        begin = time.monotonic()
        # To a file, so that what a stopped program had said is kept.
        said, stopped = self.made / "said.txt", False
        with open(said, "wb") as out:
            process = sp.Popen(parts, stdout=out, stderr=sp.STDOUT, stdin=sp.DEVNULL, env=self.env)
            try:
                process.wait(timeout=minutes * 60)
            except sp.TimeoutExpired:
                end(process)
                stopped = True
            except BaseException:
                end(process)
                raise
        self.said = said.read_bytes().decode("utf-8", "replace").replace("\r\n", "\n")
        text = self.said
        self.log.write(text + f"\n< code {process.returncode}, {time.monotonic() - begin:.1f} s\n")
        self.log.flush()
        if stopped:
            raise Failed(f"{Path(parts[0]).name} was stopped after {minutes:g} minutes")
        if process.returncode != 0:
            last = [line for line in text.splitlines() if line.strip()][-1:] or ["no message"]
            raise Failed(f"{Path(parts[0]).name} failed (code {process.returncode}): {last[0].strip()}")
        return text

    def say(self, what, value, wanted=""):
        """A line of the summary."""
        self.lines.append((what, str(value), wanted))

    def step(self, number, total, name, title, work):
        print(f"{number} of {total}: {title}", flush=True)
        folder = self.report / name
        folder.mkdir()
        begin, error = time.monotonic(), None
        with open(folder / "log.txt", "w", encoding="utf-8") as self.log:
            try:
                work(folder)
            except Failed as failure:
                error = str(failure)
            except Exception as failure:  # A report half read is still a report.
                error = f"{type(failure).__name__}: {failure}"
            if error:
                self.log.write(f"\nFAILED: {error}\n")
        seconds = time.monotonic() - begin
        peak = self.memory.peak_gb(begin)
        self.steps.append(
            {"step": name, "ok": error is None, "seconds": round(seconds, 1), "graphics_memory_peak_gb": peak, "error": error}
        )
        print(f"   {'did not work, going on' if error else 'done'}, {seconds:.0f} s", flush=True)

    def finish(self):
        """Writes the summary and the zip; whether every step worked."""
        self.memory.stop()
        (self.report / "summary.md").write_text(summary(self), encoding="utf-8")
        (self.report / "steps.json").write_text(json.dumps(self.steps, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        scrub(self.report, private_words(self.inputs))
        name = f"report{'' if self.name == 'run' else '-' + self.name}.zip"
        zipped = self.results / name
        left_out = pack(self.report, zipped)
        try:
            zipped = Path(shutil.copyfile(zipped, desktop() / name))
        except OSError as error:
            # An antivirus may keep programs from the desktop.
            print(f"It could not be put on the desktop ({error.strerror}).")
            zipped = zipped.resolve()
        failed = [step["step"] for step in self.steps if not step["ok"]]
        print()
        if failed:
            print(f"Did not work: {', '.join(failed)}. The report says why; attach it all the same.")
        if left_out:
            print(f"Left out of the zip for its size, still in {self.report}: {', '.join(left_out)}")
        print(f"The report is {zipped}")
        print("Finished")
        return not failed


def summary(kit):
    build = Path("BUILD.txt")
    lines = [
        f"# Hardware kit: {kit.name}",
        "",
        f"{KIT}, {build.read_text().strip() if build.exists() else 'no build named'}"
        + (", QUICK (its times mean nothing)" if QUICK else ""),
        "",
        "| What | Read | Wanted |",
        "| --- | --- | --- |",
        *(f"| {what} | {value} | {wanted} |" for what, value, wanted in kit.lines),
        "",
        f"Graphics memory read from: {kit.memory.source or 'nowhere'}. A peak counts everything on the card.",
        "",
        "| Step | Result | Seconds | Graphics memory, peak |",
        "| --- | --- | --- | --- |",
    ]
    for step in kit.steps:
        peak = step["graphics_memory_peak_gb"]
        lines.append(
            f"| {step['step']} | {step['error'] or 'done'} | {step['seconds']} | {'not read' if peak is None else f'{peak} GB'} |"
        )
    return "\n".join(lines) + "\n"


def private_words(files=()):
    """What would say whose computer this is, and how `files` are named."""
    words = {str(HERE), str(Path.home()), os.environ.get("USERPROFILE", ""), os.environ.get("TEMP", "")}
    names = {os.environ.get("USERNAME", ""), os.environ.get("USER", ""), platform.node()}
    # A path may be written with either slash, or doubled inside JSON.
    paths = {form for word in words for form in (word, word.replace("\\", "/"), word.replace("\\", "\\\\"))}
    named = [(Path(file).name, "<file>") for file in files]
    return named + [(word, "<folder>") for word in sorted(paths, key=len, reverse=True) if len(word) > 3] + [
        (name, "<name>") for name in sorted(names, key=len, reverse=True) if len(name) > 2
    ]


def scrub(folder, words):
    """Takes the person's folders and names out of every text in `folder`."""
    for path in folder.rglob("*"):
        if path.suffix.lower() not in {".txt", ".json", ".md"} or not path.is_file():
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for word, instead in words:
            edge = r"(?<![A-Za-z0-9])", r"(?![A-Za-z0-9])"
            pattern = re.escape(word) if instead != "<name>" else edge[0] + re.escape(word) + edge[1]
            text = re.sub(pattern, lambda _: instead, text, flags=re.IGNORECASE)
        path.write_text(text, encoding="utf-8")


def pack(folder, destination, limit=REPORT_BYTES):
    """Zips `folder`, leaving out its largest pictures and clips when it is
    too large to attach; the names left out."""
    files = sorted(path for path in folder.rglob("*") if path.is_file())
    left_out = []
    while True:
        with zipfile.ZipFile(destination, "w", zipfile.ZIP_DEFLATED) as out:
            for path in files:
                out.write(path, path.relative_to(folder).as_posix())
        large = [path for path in files if path.suffix.lower() in {".mp4", ".png", ".jpg"}]
        if destination.stat().st_size <= limit or not large:
            return left_out
        largest = max(large, key=lambda path: path.stat().st_size)
        files.remove(largest)
        left_out.append(largest.relative_to(folder).as_posix())


def desktop():
    """The desktop, which OneDrive may have moved; else the kit's folder."""
    if os.environ.get("KIT_REPORT_DIR"):
        return Path(os.environ["KIT_REPORT_DIR"])
    named = powershell("[Environment]::GetFolderPath('Desktop')")
    return Path(named) if named and Path(named).is_dir() else HERE


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


# --- The measurements of `run` ------------------------------------------


def machine(kit, folder):
    facts = {
        "system": platform.platform(),
        "processors": os.cpu_count(),
        "processor": powershell("(Get-CimInstance Win32_Processor).Name"),
        "memory_gb": powershell("[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)"),
        "graphics": powershell(
            "Get-CimInstance Win32_VideoController | % { \"$($_.Name), driver $($_.DriverVersion),"
            " $($_.CurrentHorizontalResolution) x $($_.CurrentVerticalResolution) at $($_.CurrentRefreshRate) Hz\" }"
        ).splitlines(),
        "graphics_memory_at_rest_gb": kit.memory.peak_gb(0),
    }
    (folder / "machine.json").write_text(json.dumps(facts, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    kit.say("Graphics card", "; ".join(facts["graphics"]) or "not read")
    kit.say("Processor", f"{facts['processor'] or 'not read'}, {facts['processors']} threads")


def media(kit, folder):
    """S2.01, S2.02: encoders, proxies, preview start and the final render."""
    problem = None
    try:
        kit.command(program("measure"), "--work-dir", kit.made / "media", minutes=30)
    except Failed as failure:
        # It stops at the first encoder that fails: what came before counts.
        problem = failure
    text = kit.said
    (folder / "measure.md").write_text(text, encoding="utf-8")
    found = re.search(r"working encoders: (.*?) \(detected in (.*?)\)", text)
    kit.say("Encoders that work", found[1] if found else "not read", "the card's own among them (`h264_nvenc` on NVIDIA)")
    kit.say("Finding them", found[2] if found else "not read")
    for row in re.findall(r"^\| (.*?) proxies, 60 s timeline \| 960x540 \| (.*?) \| (.*?) \|$", text, re.M):
        kit.say(f"Preview start, {row[0]}", f"{row[1]} from 0 s, {row[2]} from 31.7 s", "under 1000 ms")
    for row in re.findall(r"^\| (\w+) \| ([\d.]+ s) \| (.*?) \| (.*?) \|$", text, re.M):
        kit.say(f"Render of 60 s, `{row[0]}`", f"{row[1]}, {row[2]}")
    if problem:
        raise problem


def preview(kit, folder):
    """S2.03: frames to the screen, at two sizes, moving and still."""
    proxies = sorted((kit.made / "media").glob("proxy-mjpeg*-0.mkv"))
    if not proxies:
        raise Failed("no proxy to play: the media step did not make it")
    # The proxy is 5 s long; the probe plays 10.
    clip = kit.made / "preview.mkv"
    kit.command(FFMPEG, "-v", "error", "-y", "-stream_loop", "3", "-i", proxies[0], "-an", "-c", "copy", clip)
    text = ""
    for size in ["960x540", "1920x1080"]:
        for mode in ["", "static"]:
            out = kit.command(program("preview_probe"), clip, size, "3" if QUICK else "10", *([mode] if mode else []), minutes=3)
            text += f"## {size} {mode or 'playing'}\n\n{out}\n"
            row = re.search(r"^\| \d+x\d+ \| (.*?) \| (.*?) \| (.*?) \| (.*?) \| (.*?) \|$", out, re.M)
            if row is None:
                raise Failed(f"the probe gave no table at {size}")
            if mode:
                kit.say(f"Still picture at {size}", row[5], "close to the one playing")
            else:
                kit.say(f"Playing at {size}", f"{row[1]}, {row[2]} dropped, {row[5]}", "about 30 fps, 0 dropped")
    (folder / "preview.md").write_text(text, encoding="utf-8")


def idle(kit, folder):
    """S2.07: Bardo with nothing moving, on this card.

    Only a Bardo the person left open is looked at. The kit never starts
    one: it would go on with the jobs left in it, paid ones among them.
    """
    running = powershell(
        "Get-CimInstance Win32_Process -Filter \"Name = 'bardo.exe'\""
        " | ? { $_.CommandLine -notmatch '--agent' } | % { $_.ProcessId }"
    ).split()
    if not running:
        kit.say("Bardo at rest", "Bardo was not open: not measured")
        return
    used = f"(Get-Process -Id {running[0]}).TotalProcessorTime.TotalSeconds.ToString([cultureinfo]::InvariantCulture)"
    shares = []
    # The lower of two: one may catch something it does now and then.
    for _ in range(2):
        before, begin = powershell(used), time.monotonic()
        time.sleep(5 if QUICK else 20)
        after, seconds = powershell(used), time.monotonic() - begin
        if not before or not after:
            raise Failed("Windows did not say how much processor Bardo used")
        shares.append(100 * (float(after) - float(before)) / seconds)
    kit.log.write(f"{shares} % of one core\n")
    kit.say("Bardo at rest", f"{min(shares):.1f}% of one core", "about 2% on a runner with no card")


def on_directml(text):
    """How many of the models an `info` lists run on DirectML, and how many
    do not."""
    places = re.findall(r"\bon (DirectMl|Cpu)\b", text)
    return places.count("DirectMl"), places.count("Cpu")


def say_directml(kit, what, text):
    yes, no = on_directml(text)
    kit.say(f"{what}: models on DirectML", f"{yes} of {yes + no}", "all")


def vision(kit, folder):
    """S2.11 to S2.13: face mesh, mask and depth of a take."""
    probe, models = program("vision-probe"), ["--models", "models/vision"]
    say_directml(kit, "Vision", kit.command(probe, "info", *models, "--ep", "directml"))
    few = ["--frames", "40"] if QUICK else []
    for ep in ["directml", "cpu"]:
        out = folder / f"bench-{ep}.json"
        kit.command(probe, "bench", *models, "--video", "media/takes/take-head-30s.mp4", "--ep", ep, "--out", out, *few, minutes=40)
        r = read(out)
        steps = [("face", r["face"]), ("mask", r["mask"])] + [(f"depth {d['variant']}", d) for d in r["depth"]]
        kit.say(f"Vision asked for {ep}, ms a frame", ", ".join(f"{name} {s['ms_per_frame']:.1f} on {s['common']['ep']}" for name, s in steps))


def cutout(kit, folder):
    """S2.16 to S2.19: speed, memory, and the same picture on both."""
    probe, models = program("cutout-probe"), ["--models", "models/cutout", "--model", CUTOUT]
    info = kit.command(probe, "info", *models, "--ep", "directml", "--placement", "--out", folder / "info-directml.json")
    say_directml(kit, "Cutout", info)
    photos = "media/photos/box-1.jpg" if QUICK else "media/photos"
    for ep, more in [("directml", []), ("cpu", ["--no-arena"])]:
        out, made = folder / f"cut-{ep}.json", kit.made / f"cutout-{ep}"
        kit.command(probe, "cut", *models, "--photos", photos, "--ep", ep, *more, "--runs", "1" if QUICK else "3", "--out", made, "--report", out, minutes=40)
        model = read(out)["models"][0]
        ms = statistics.median(photo["run_ms_median"] for photo in model["photos"])
        kit.say(f"Cutout asked for {ep}", f"{ms:.0f} ms a photo on {model['ep']}, {model['memory_peak_mb']:.0f} MB of memory")
        for name in ["box-1", "glass-4", "fine-1"]:
            picture = made / f"{name}.{CUTOUT}.jpg"
            if picture.exists():
                shutil.copyfile(picture, folder / f"{name}-{ep}.jpg")


def on_card(text, model):
    """Whether an `info` says that this model runs on the card."""
    return re.search(rf"^{model} on DirectMl\b", text, re.M) is not None


def few_frames(text, *models):
    """A frame takes seconds on the processor: were the card not used, the
    whole take would take hours."""
    if QUICK:
        return ["--frames", "3"]
    return [] if all(on_card(text, model) for model in models) else ["--frames", "30"]


def animate(kit, take, look, out, *more, ep="directml", minutes=40):
    kit.command(
        program("liveportrait-probe"), "animate", "--models", "models/liveportrait", "--vision", "models/vision",
        "--take", take, "--look", look, "--ep", ep, "--out", out, *more, minutes=minutes,
    )


def portrait_test(kit, folder):
    """S14.72 to S14.75, S14.78: LivePortrait on the test take."""
    info = kit.command(
        program("liveportrait-probe"), "info", "--models", "models/liveportrait", "--ep", "directml", "--placement",
        "--out", folder / "info-directml.json",
    )
    say_directml(kit, "LivePortrait", info)
    for name, entry in read(folder / "info-directml.json").items():
        if name in {"warping_module", "warping_module_gridsample"}:
            left = entry.get("error") or entry["placement"]["on_cpu"] or "nothing"
            kit.say(f"LivePortrait, `{name}` left on the processor", left, "nothing" if name == "warping_module" else "")
    whole, sampled, half = "warping_module", "warping_module_gridsample", ["warping_module_fp16", "spade_generator_fp16"]
    runs = [
        ("directml", "directml", few_frames(info, whole, "spade_generator")),
        ("gridsample", "directml", ["--warp", sampled, *few_frames(info, sampled, "spade_generator")]),
        ("fp16", "directml", ["--warp", half[0], "--generator", half[1], *few_frames(info, *half)]),
        ("cpu", "cpu", ["--frames", "3" if QUICK else "30"]),
    ]
    problems = []
    for name, ep, more in runs:
        clip, out = kit.made / f"portrait-{name}.mp4", folder / f"{name}.json"
        begin = time.monotonic()
        try:
            animate(kit, "media/takes/take-head-20s.mp4", "media/looks/mona-lisa.jpg", clip, "--report", out, *more, ep=ep)
        except Failed as failure:
            problems.append(f"{name}: {failure}")
            continue
        peak = kit.memory.peak_gb(begin)
        kit.say(
            f"LivePortrait, 30 s take, {name}",
            f"{read(out)['projected_30s_take_s']:.0f} s" + (f", graphics memory {peak} GB" if peak and ep == "directml" else ""),
            "300 s or less" if name == "directml" else "",
        )
        if ep == "directml":
            stills(kit, clip, folder, name)
    if problems:
        raise Failed("; ".join(problems))


def stills(kit, clip, folder, name):
    """Three pictures of a clip, to compare it with another."""
    for at in ["0"] if QUICK else ["2", "9", "16"]:
        kit.command(FFMPEG, "-v", "error", "-y", "-ss", at, "-i", clip, "-frames:v", "1", "-q:v", "3", folder / f"{name}-{at}s.jpg")


def guides(kit, folder):
    """S12.957: the motion guide's renderers on the card and off it."""
    made = kit.made / "guides"
    cpp = ["--cpp-gpu", "guide/d3d11", "--cpp-cpu", "guide/cpu"] if WINDOWS else []
    quick = ["--runs", "1", "--only", "starter"] if QUICK else ["--runs", "3"]
    problem = None
    try:
        kit.command(sys.executable, "guide/bench.py",  "--probe", HERE / program("motion-guide-probe"), "--ffmpeg", HERE / FFMPEG,
                    "--scenes", "guide/scenes", "--out", made, *cpp, *quick, minutes=60)
    except Failed as failure:
        # Its report is written again after every scene.
        if not (made / "report.json").exists():
            raise
        problem = failure
    shutil.copyfile(made / "report.json", folder / "report.json")
    report = read(made / "report.json")
    adapters, seconds, worst = {}, {}, {}
    for scene in report["scenes"].values():
        for kind, adapter in scene["adapters"].items():
            adapters.setdefault(kind, set()).add(adapter)
        for label, times in scene["export_seconds"].items():
            seconds.setdefault(label, []).append(times["median"])
        for label, match in scene["match"].items():
            pair = label.split(" (")[0]
            worst[pair] = max(worst.get(pair, 0), match["worst_frame_share_over_8"])
    for kind in ["rust-gpu", "cpp-gpu"]:
        if kind in adapters:
            kit.say(f"Motion guide, card of `{kind}`", ", ".join(sorted(adapters[kind])), "the real card")
    for label, times in seconds.items():
        kit.say(f"Motion guide, `{label}`", f"{statistics.median(times):.1f} s a scene (median)")
    for pair, share in worst.items():
        kit.say(f"Motion guide, {pair}", f"{100 * share:.3f}% of the worst frame differs", "0 or edge pixels only")
    if problem:
        raise problem


def depth(kit, folder):
    """The speed of depth motion (#480): the depth of a still on the card
    and on the processor, and a clip that moves with it."""
    for where, more in [("card", []), ("processor", ["--cpu"])]:
        made, out = kit.made / f"depth-{where}", folder / f"{where}.json"
        kit.command(
            program("depth-motion-probe"), "--models", "models/vision", "--stills", "media/stills", "--ffmpeg", HERE / FFMPEG,
            "--out", made, "--motions", "zoom_in", "--methods", "mesh", "--report", out, *more,
            *(["--only", "photo-iceland", "--seconds", "1"] if QUICK else []), minutes=30,
        )
        rows = read(out)["stills"]
        reading = statistics.median(row["depth_ms"] for row in rows)
        clip = statistics.median(row["clips"][0]["ms"] for row in rows)
        kit.say(f"Depth motion, asked for the {where}", f"depth of a still {reading:.0f} ms on the {rows[0]['device'].split(' (')[0]}, clip of 5 s {clip / 1000:.1f} s")
        for row in rows[:3]:
            shutil.copyfile(made / f"{row['still']}-depth.png", folder / f"{row['still']}-{where}.png")


def run():
    kit = Kit("run")
    steps = [
        ("machine", "what this computer has", machine),
        ("idle", "Bardo at rest, if you left it open", idle),
        ("media", "encoders, previews and renders", media),
        ("preview", "a test video on screen (four windows open and close)", preview),
        ("vision", "face, mask and depth of a take", vision),
        ("cutout", "products cut out of photos", cutout),
        ("portrait", "a portrait moved by a take (the longest)", portrait_test),
        ("guides", "motion guides", guides),
        ("depth", "stills moved with depth", depth),
    ]
    only = os.environ.get("KIT_ONLY")
    if only:
        steps = [step for step in steps if step[0] in only.split(",")]
    for number, (name, title, work) in enumerate(steps, 1):
        kit.step(number, len(steps), name, title, lambda folder, work=work: work(kit, folder))
    return kit.finish()


# --- The person's own recording and look ---------------------------------


def inputs(folder, kinds):
    return sorted(p for p in Path(folder).iterdir() if p.suffix.lower() in kinds) if Path(folder).is_dir() else []


def steady(kit, video, number):
    """The recording at a constant 30 frames a second, upright, as Bardo and
    the probes take it; at most 30 s. Under a name that says nothing."""
    out = kit.made / f"take-{number}.mp4"
    kit.command(
        FFMPEG, "-v", "error", "-y", "-i", video, "-t", "3" if QUICK else TAKE_SECONDS, "-map", "0:v:0", "-map", "0:a:0?",
        "-vf", "scale='min(1920,iw)':'min(1920,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2,fps=30,format=yuv420p",
        "-c:v", "libopenh264", "-b:v", "16M", "-c:a", "aac", out,
    )
    size = kit.command(FFPROBE, "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x", out)
    width, height = map(int, size.strip().split("x")[:2])
    return out, width, height


def take():
    """S2.14, S2.15: mesh, mask and depth of the person's recordings."""
    videos = inputs("my-take", VIDEOS)
    if not videos:
        print("There is no video in the my-take folder. Put your recordings there and start this again.")
        return False
    kit = Kit("take")
    kit.inputs = videos

    def analyse(folder, video, number):
        clip, width, height = steady(kit, video, number)
        probe, common = program("vision-probe"), ["--models", "models/vision", "--video", clip, "--ep", "directml"]
        upright = height > width
        kit.say(f"Recording {number}", f"{width} x {height}")
        wanted = [("face", []), ("mask", []), ("depth", ["--variant", "video", "--size", "504x280" if upright else "280x504"])]
        for what, more in wanted:
            out = kit.command(probe, what, *common, *more, "--overlay", kit.made / f"take-{number}-{what}.mp4", minutes=40)
            (folder / f"{what}.json").write_text(out[out.index("{"):], encoding="utf-8")
            r = read(folder / f"{what}.json")
            extra = {
                "face": lambda: f"face in {r['frames_with_face']} of {r['common']['frames']} frames",
                "mask": lambda: f"{r['jumps']} jumps, smallest overlap {r['min_iou']:.2f}",
                "depth": lambda: f"background flicker {r['background_flicker']:.4f}",
            }[what]()
            kit.say(f"Recording {number}, {what}", f"{r['ms_per_frame']:.1f} ms a frame on {r['common']['ep']}, {extra}")

    for number, video in enumerate(videos, 1):
        kit.step(number, len(videos), f"take-{number}", f"recording {number}", lambda folder, v=video, n=number: analyse(folder, v, n))
    show(kit.made)
    return kit.finish()


def portrait():
    """S14.76: the look moved by the recording, in both references."""
    videos, looks = inputs("my-take", VIDEOS), inputs("look", PICTURES)
    if not videos or not looks:
        print("Put your recording in the my-take folder and one picture of the look (JPG or PNG) in the look folder, and start this again.")
        return False
    print("Using the first recording and the first picture of those folders, by name.")
    kit = Kit("portrait")
    kit.inputs = [videos[0], looks[0]]
    clip, few, look = None, [], kit.made / "look.png"

    def prepare(_):
        nonlocal clip, few
        clip, _, _ = steady(kit, videos[0], 1)
        # Within what the encoder takes, and even on both sides.
        fit = "scale='min(2160,iw)':'min(2160,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
        kit.command(FFMPEG, "-v", "error", "-y", "-i", looks[0], "-frames:v", "1", "-vf", fit, look)
        info = kit.command(program("liveportrait-probe"), "info", "--models", "models/liveportrait", "--ep", "directml")
        few = few_frames(info, "warping_module", "spade_generator")
        kit.say("Runs on the card", "yes" if on_card(info, "warping_module") else "no: only the first frames are made", "yes")

    def one(folder, reference):
        if clip is None or not look.exists():
            raise Failed("the recording or the picture could not be read")
        out = folder / "report.json"
        moved = kit.made / f"{reference}.mp4"
        animate(
            kit, clip, look, moved, "--max-dim", "0", "--reference", reference,
            "--report", out, *few, minutes=60,
        )
        kit.command(
            FFMPEG, "-v", "error", "-y", "-i", clip, "-i", moved,
            "-filter_complex", "[0:v]scale=-2:1080,setsar=1[a];[1:v]scale=-2:1080,setsar=1[b];[a][b]hstack=shortest=1[v]",
            "-map", "[v]", "-map", "0:a:0?", "-c:v", "libopenh264", "-b:v", "12M", "-c:a", "aac", "-shortest",
            kit.made / f"{reference}-side-by-side.mp4",
        )
        r = read(out)
        kit.say(f"Look, {reference}", f"30 s take in {r['projected_30s_take_s']:.0f} s, {r['frames_without_face']} frames without a face, pasted at {r['paste_upscale']:.2f} times", "at most 1 time")

    kit.step(1, 3, "prepare", "your recording and picture", prepare)
    for number, reference in enumerate(["closed-mouth", "first"], 2):
        kit.step(number, 3, reference, f"the look moved by it, {reference}", lambda folder, r=reference: one(folder, r))
    show(kit.made)
    return kit.finish()


def show(folder):
    """Opens the videos to watch; the zip has none of them."""
    print(f"The videos to watch are in {folder}")
    if WINDOWS and not QUICK:
        os.startfile(HERE / folder)


def check():
    missing = [path.as_posix() for path in NEEDED if not (HERE / path).is_file()]
    if missing:
        print("The kit is not whole. Extract the whole zip to a folder and start again; an antivirus may also have taken a file.")
        print("Missing: " + ", ".join(missing))
    return not missing


def main():
    commands = {"run": run, "take": take, "portrait": portrait, "check": lambda: True}
    if len(sys.argv) != 2 or sys.argv[1] not in commands:
        sys.exit(__doc__)
    os.chdir(HERE)
    sys.stdout.reconfigure(errors="replace")
    if not check():
        return 1
    with awake():
        return 0 if commands[sys.argv[1]]() else 1


if __name__ == "__main__":
    sys.exit(main())
