"""Times and compares the motion-guide renderers of spike #606.

For each scene: export time to MP4 (median of three, renderer piped into
the same ffmpeg command, as the reference's guide.py does), the per-frame
difference between renderers on the same JSON, and a sample frame from the
middle of each shot. Writes a JSON report.

python tools/bench.py --probe <motion-guide-probe> --ffmpeg <ffmpeg>
    [--cpp-gpu <dir with film.exe, Guide.dll, preview.hlsl>]
    [--cpp-cpu <dir with film.exe and Guide.dll built from cpu.cpp>]
    --scenes scenes --out out [--runs 3] [--fallback]
"""
import argparse, json, os, platform, statistics, subprocess as sp, sys, time
from pathlib import Path
import numpy as np

PASSES = {"guide": (0, 0), "clean": (0, 1), "wire": (1, 0), "depth": (2, 0), "ids": (3, 0)}


def renderer_cmd(a, kind, scene, first, count, pss="guide", size=(1920, 1080)):
    """The command that writes raw RGB frames, and its environment and folder."""
    env = dict(os.environ, MOTION_GUIDE_SCENE=str(scene.resolve()))
    if kind.startswith("rust"):
        cmd = [a.probe, "render", str(scene), "--renderer", kind.split("-")[1], "--pass", pss,
               "--size", f"{size[0]}x{size[1]}", "--first", str(first), "--count", str(count)]
        if a.fallback and kind == "rust-gpu":
            cmd.append("--fallback")
        return cmd, env, None
    folder = Path(a.cpp_gpu if kind == "cpp-gpu" else a.cpp_cpu).resolve()
    exe = folder / ("film.exe" if os.name == "nt" else "film")
    layer, clean = PASSES[pss]
    return [str(exe), str(first), str(count), str(layer), str(clean)], env, str(folder)


def encoder(ffmpeg):
    out = sp.run([ffmpeg, "-hide_banner", "-encoders"], capture_output=True, text=True).stdout
    return "libopenh264" if "libopenh264" in out else "libx264"


def export(a, kind, scene, frames, fps, size, dst):
    """Renderer piped into ffmpeg, as guide.py does; seconds from launch to MP4."""
    cmd, env, cwd = renderer_cmd(a, kind, scene, 0, frames, size=size)
    enc = [a.ffmpeg, "-v", "error", "-nostdin", "-y", "-f", "rawvideo", "-framerate", str(fps), "-pixel_format", "rgb24",
           "-video_size", f"{size[0]}x{size[1]}", "-i", "pipe:0", "-vf", "format=yuv420p", "-an", "-c:v", a.encoder,
           "-b:v", "8M", "-movflags", "+faststart", str(dst)]
    begin = time.perf_counter()
    src = sp.Popen(cmd, env=env, cwd=cwd, stdout=sp.PIPE, stderr=sp.PIPE)
    enc_run = sp.run(enc, stdin=src.stdout)
    src.stdout.close()
    err = src.stderr.read().decode("utf-8", "replace")
    src.wait()
    seconds = time.perf_counter() - begin
    if src.returncode or enc_run.returncode:
        raise RuntimeError(f"{kind} {scene.name}: renderer {src.returncode}, encoder {enc_run.returncode}: {err}")
    adapter = err.split("Hardware adapter: ")[-1].splitlines()[0] if "Hardware adapter: " in err else "?"
    return seconds, adapter


def frames_of(a, kind, scene, first, count, pss, size):
    cmd, env, cwd = renderer_cmd(a, kind, scene, first, count, pss, size)
    p = sp.Popen(cmd, env=env, cwd=cwd, stdout=sp.PIPE, stderr=sp.DEVNULL)
    n = size[0] * size[1] * 3
    try:
        for _ in range(count):
            buf = p.stdout.read(n)
            if len(buf) != n:
                raise RuntimeError(f"{kind} {scene.name} {pss}: short frame")
            yield np.frombuffer(buf, np.uint8).reshape(size[1], size[0], 3)
    finally:
        p.stdout.close()
        p.wait()


def compare(a, ref, other, scene, frames, pss, size, keep):
    """Per-frame difference; keeps the frames listed in `keep` as PNG pairs."""
    worst_mean, worst_share, means, shares = 0.0, 0.0, [], []
    for i, (x, y) in enumerate(zip(frames_of(a, ref, scene, 0, frames, pss, size), frames_of(a, other, scene, 0, frames, pss, size))):
        d = np.abs(x.astype(np.int16) - y.astype(np.int16)).max(axis=2)
        means.append(float(d.mean()))
        shares.append(float((d > 8).mean()))
        if i in keep:
            for kind, img in ((ref, x), (other, y)):
                png = a.out / "frames" / f"{scene.stem}-{pss}-{i:03d}-{kind}.png"
                if not png.exists():
                    sp.run([a.ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pixel_format", "rgb24", "-video_size", f"{size[0]}x{size[1]}",
                            "-i", "pipe:0", "-frames:v", "1", str(png)], input=img.tobytes(), check=True)
    return {"mean_abs": round(statistics.mean(means), 4), "worst_frame_mean_abs": round(max(means), 4),
            "share_pixels_over_8": round(statistics.mean(shares), 6), "worst_frame_share_over_8": round(max(shares), 6)}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--probe", required=True)
    p.add_argument("--ffmpeg", required=True)
    p.add_argument("--cpp-gpu")
    p.add_argument("--cpp-cpu")
    p.add_argument("--scenes", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--runs", type=int, default=3)
    p.add_argument("--fallback", action="store_true")
    p.add_argument("--only", help="comma-separated scene names")
    a = p.parse_args()
    a.encoder = encoder(a.ffmpeg)
    (a.out / "frames").mkdir(parents=True, exist_ok=True)
    (a.out / "mp4").mkdir(parents=True, exist_ok=True)
    kinds = ["rust-gpu", "rust-cpu"] + (["cpp-gpu"] if a.cpp_gpu else []) + (["cpp-cpu"] if a.cpp_cpu else [])
    ref = "cpp-gpu" if a.cpp_gpu else "cpp-cpu" if a.cpp_cpu else "rust-cpu"
    report = {"machine": platform.platform(), "cpu": platform.processor(), "cores": os.cpu_count(), "encoder": a.encoder,
              "reference_renderer": ref, "scenes": {}}
    scenes = sorted(a.scenes.glob("*.json"))
    if a.only:
        scenes = [s for s in scenes if s.stem in a.only.split(",")]
    for scene in scenes:
        info = json.loads(sp.check_output([a.probe, "info", str(scene)]))
        frames, fps = info["frames"], info["fps"]
        middles, start = [], 0
        for s in info["shots"]:
            middles.append(start + s["frames"] // 2)
            start += s["frames"]
        r = {"info": info, "export_seconds": {}, "adapters": {}, "match": {}}
        sizes = [(1920, 1080), (1080, 1920)]
        for kind in kinds:
            for size in sizes:
                if kind.startswith("cpp") and size != (1920, 1080):
                    continue  # the engine is fixed at 1920 x 1080
                label = f"{kind} {size[0]}x{size[1]}"
                times = []
                for run in range(a.runs):
                    dst = a.out / "mp4" / f"{scene.stem}-{kind}-{size[0]}x{size[1]}.mp4"
                    sec, adapter = export(a, kind, scene, frames, fps, size, dst)
                    times.append(round(sec, 3))
                r["export_seconds"][label] = {"median": statistics.median(times), "runs": times}
                r["adapters"][kind] = adapter
                print(f"{scene.stem:14} {label:22} {statistics.median(times):8.2f} s  {adapter}", flush=True)
        for kind in kinds:
            if kind == ref:
                continue
            passes = list(PASSES) if scene.stem == "starter" else ["guide"]
            for pss in passes:
                r["match"][f"{kind} vs {ref} ({pss})"] = compare(a, ref, kind, scene, frames, pss, (1920, 1080), set(middles))
                print(f"{scene.stem:14} match {kind} vs {ref} {pss}: {r['match'][f'{kind} vs {ref} ({pss})']}", flush=True)
        # Portrait frames from the Rust renderer, for the record.
        for i in middles:
            png = a.out / "frames" / f"{scene.stem}-guide-{i:03d}-rust-gpu-1080x1920.png"
            img = next(frames_of(a, "rust-gpu", scene, i, 1, "guide", (1080, 1920)))
            sp.run([a.ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pixel_format", "rgb24", "-video_size", "1080x1920",
                    "-i", "pipe:0", "-frames:v", "1", str(png)], input=img.tobytes(), check=True)
        report["scenes"][scene.stem] = r
        (a.out / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, sp.CalledProcessError) as e:
        sys.exit(str(e))
