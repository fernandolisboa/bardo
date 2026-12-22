#!/usr/bin/env python3
"""Runs the probe over the ten scenes, the guides and other Blenders.

bench.py times    --probe P --blender B --assets A --out O [--engines CYCLES,EEVEE]
    Two frames of each scene at 1920 x 1080; the clip's time is worked out as
    build + 150 frames. A renderer that cannot start is reported, not fatal.
bench.py guides   --probe P --blender B --guides G --ffmpeg F --out O [--engines ...]
    The five motion guides of #606 at 1920 x 1080: three frames of each, from
    which the export's time is worked out; the shortest with Workbench also
    in full, launch to MP4.
bench.py versions --probe P --blenders B1,B2,... --assets A --out O
    Every scene's frame 75, small, in each Blender, against the first one's.
    Needs numpy and Pillow.

`--open` runs without the sandbox.
"""
import argparse
import json
import pathlib
import subprocess
import time

HERE = pathlib.Path(__file__).resolve().parent.parent


def finals():
    for line in (HERE / "scenes/final.txt").read_text().splitlines():
        name, attempt = line.split()
        yield name, HERE / "scenes" / attempt / f"{name}.py"


def draw(a, blender, scene, work, pairs, more=()):
    command = [a.probe, "draw", "--blender", str(blender), "--scene", str(scene), "--work", str(work), *more]
    if a.open:
        command.append("--open")
    began = time.perf_counter()
    done = subprocess.run(command + [f"{k}={v}" for k, v in pairs.items()], capture_output=True, text=True, encoding="utf-8", errors="replace")
    took = time.perf_counter() - began
    if done.returncode:
        words = [line for line in done.stderr.splitlines() if line.strip()]
        return None, " | ".join(words[-3:])[-300:], took
    return json.loads(done.stdout.splitlines()[-1]), "", took


def times(a, out):
    rows = []
    for engine in a.engines.split(","):
        samples = {"CYCLES": 32, "EEVEE": 32}.get(engine, 8)
        for name, scene in finals():
            pairs = {"engine": engine, "samples": samples, "only": "1,75"}
            report, why, _ = draw(a, a.blender, scene, out / f"{engine}-{name}", pairs, ["--assets", a.assets])
            if report is None:
                rows.append({"engine": engine, "scene": name, "failed": why})
                print(engine, name, "FAILED", why, flush=True)
                break  # the renderer, not the scene
            start = report["blender_s"] - sum(report["frame_s"])
            clip = start + 150 * report["frame_s"][1]
            rows.append({"engine": engine, "scene": name, "start_s": round(start, 1), "frame_s": report["frame_s"], "clip_min": round(clip / 60, 1)})
            print(rows[-1], flush=True)
    return rows


def guides(a, out):
    rows = []
    for engine in a.engines.split(","):
        for scene in sorted(pathlib.Path(a.guides).glob("*.json")):
            frames = sum(shot["frames"] for shot in json.loads(scene.read_text())["shots"])
            whole = engine == "WORKBENCH" and scene.stem == "starter"
            pairs = {"engine": engine, "samples": {"CYCLES": 4, "EEVEE": 4}.get(engine, 1)}
            if not whole:
                pairs["only"] = f"1,{frames // 2},{frames}"
            report, why, took = draw(a, a.blender, scene, out / f"guide-{engine}-{scene.stem}", pairs, ["--ffmpeg", a.ffmpeg] if whole else [])
            if report is None:
                rows.append({"engine": engine, "guide": scene.stem, "failed": why})
                print(engine, scene.stem, "FAILED", why, flush=True)
                break
            row = {"engine": engine, "guide": scene.stem, "frames": frames}
            if whole:
                row["export_s"] = round(took, 1)
            else:
                start = report["blender_s"] - sum(report["frame_s"])
                each = sum(report["frame_s"][1:]) / 2
                row |= {"frame_s": round(each, 2), "export_s_worked_out": round(start + frames * each)}
            rows.append(row)
            print(row, flush=True)
    return rows


def versions(a, out):
    import numpy as np
    from PIL import Image

    rows, first = [], {}
    for blender in a.blenders.split(","):
        for name, scene in finals():
            work = out / f"{pathlib.Path(blender).parent.name}-{name}"
            pairs = {"size": "480x270", "samples": 32, "only": "75"}
            report, why, _ = draw(a, blender, scene, work, pairs, ["--assets", a.assets])
            if report is None:
                rows.append({"blender": pathlib.Path(blender).parent.name, "scene": name, "failed": why})
            else:
                frame = np.asarray(Image.open(work / "out/0075.png")).astype(int)
                first.setdefault(name, frame)
                off = float(np.abs(frame - first[name]).mean())
                rows.append({"blender": report["blender"], "scene": name, "mean_difference": round(off, 2)})
            print(rows[-1], flush=True)
    return rows


def main():
    p = argparse.ArgumentParser()
    p.add_argument("what", choices=["times", "guides", "versions"])
    for flag in ("probe", "blender", "blenders", "assets", "guides", "ffmpeg", "out"):
        p.add_argument(f"--{flag}")
    p.add_argument("--engines", default="CYCLES")
    p.add_argument("--open", action="store_true")
    a = p.parse_args()
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    rows = {"times": times, "guides": guides, "versions": versions}[a.what](a, out)
    (out / f"{a.what}.json").write_text("".join(json.dumps(row) + "\n" for row in rows))


main()
