"""The report's figures, from the probe's clips.

    python tools/figures.py OUT FIGURES FFMPEG [--videos VIDEOS]

For every still and motion in OUT (the probe's --out folder) it writes
FIGURES/<still>-<motion>.jpg: the last frame of the three clips side by
side (Bardo's motion today, `displace`, the mesh), and under them the same
three frames cut to the square of the picture where depth changes most,
drawn twice as large. With --videos it also writes the three clips side
by side, small, into VIDEOS/<still>-<motion>.mp4.
"""

import argparse
import json
import pathlib
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw

METHODS = ["zoom", "displace", "mesh"]
LABELS = {"zoom": "today", "displace": "displace", "mesh": "mesh"}
ZOOM = 1.15  # Medium (ADR-0019)
CROP = 240


def last_frame(ffmpeg: str, clip: pathlib.Path) -> Image.Image:
    raw = subprocess.run(
        [ffmpeg, "-v", "error", "-sseof", "-0.2", "-i", str(clip), "-frames:v", "1",
         "-f", "image2pipe", "-c:v", "png", "-update", "1", "-"],
        check=True, capture_output=True,
    ).stdout
    import io
    return Image.open(io.BytesIO(raw)).convert("RGB")


def edge_spot(depth: Image.Image, motion: str) -> tuple[int, int]:
    """The centre, in the last frame, of the square where depth changes
    most (gradient summed over the square), within the end view."""
    d = np.asarray(depth, dtype=np.float32) / 255.0
    h, w = d.shape
    gy, gx = np.gradient(d)
    g = np.hypot(gx, gy)
    # Where the end view of the motion sits in the whole picture.
    zoom = 1.0 if motion == "zoom_out" else ZOOM
    vw, vh = w / zoom, h / zoom
    end_x = {"pan_right": 1.0, "pan_left": 0.0}.get(motion, 0.5)
    end_y = {"pan_down": 1.0, "pan_up": 0.0}.get(motion, 0.5)
    ox = (w - vw) * end_x
    oy = (h - vh) * end_y
    half = CROP / 2 / zoom
    best, spot = -1.0, (w // 2, h // 2)
    integral = g.cumsum(0).cumsum(1)
    step = 8
    for cy in np.arange(oy + half, oy + vh - half, step):
        for cx in np.arange(ox + half, ox + vw - half, step):
            x0, y0, x1, y1 = int(cx - half), int(cy - half), int(cx + half), int(cy + half)
            s = integral[y1, x1] - integral[y0, x1] - integral[y1, x0] + integral[y0, x0]
            if s > best:
                best, spot = s, (cx, cy)
    # To the last frame's pixels.
    return int((spot[0] - ox) * zoom), int((spot[1] - oy) * zoom)


def labelled(image: Image.Image, text: str) -> Image.Image:
    draw = ImageDraw.Draw(image)
    draw.rectangle([0, 0, 9 * len(text) + 12, 22], fill=(0, 0, 0))
    draw.text((6, 5), text, fill=(255, 255, 255))
    return image


def figure(out: pathlib.Path, figures: pathlib.Path, ffmpeg: str, still: str, motion: str) -> None:
    frames = {m: last_frame(ffmpeg, out / f"{still}-{motion}-{m}.mp4") for m in METHODS}
    depth = Image.open(out / f"{still}-depth.png").convert("L")
    w, h = frames["zoom"].size
    cx, cy = edge_spot(depth, motion)
    cx = min(max(cx, CROP // 2), w - CROP // 2)
    cy = min(max(cy, CROP // 2), h - CROP // 2)
    box = (cx - CROP // 2, cy - CROP // 2, cx + CROP // 2, cy + CROP // 2)
    tile_w = 480 if w > h else 320
    tile_h = round(tile_w * h / w)
    crop_size = tile_w
    sheet = Image.new("RGB", (tile_w * 3, tile_h + crop_size), (0, 0, 0))
    for i, m in enumerate(METHODS):
        whole = frames[m].resize((tile_w, tile_h), Image.LANCZOS)
        draw = ImageDraw.Draw(whole)
        s = tile_w / w
        draw.rectangle([box[0] * s, box[1] * s, box[2] * s, box[3] * s], outline=(255, 200, 0), width=2)
        sheet.paste(labelled(whole, LABELS[m]), (i * tile_w, 0))
        sheet.paste(frames[m].crop(box).resize((crop_size, crop_size), Image.NEAREST), (i * tile_w, tile_h))
    sheet.save(figures / f"{still}-{motion}.jpg", quality=85)


def video(out: pathlib.Path, videos: pathlib.Path, ffmpeg: str, still: str, motion: str, vertical: bool) -> None:
    tile = "360:640" if vertical else "640:360"
    inputs = []
    for m in METHODS:
        inputs += ["-i", str(out / f"{still}-{motion}-{m}.mp4")]
    graph = ";".join(f"[{i}:v]scale={tile}:flags=lanczos[v{i}]" for i in range(3))
    graph += ";[v0][v1][v2]hstack=3,format=yuv420p[v]"
    subprocess.run(
        [ffmpeg, "-v", "error", "-y", *inputs, "-filter_complex", graph, "-map", "[v]",
         "-c:v", "libx264", "-crf", "24", "-preset", "slow", "-movflags", "+faststart",
         str(videos / f"{still}-{motion}.mp4")],
        check=True,
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=pathlib.Path)
    parser.add_argument("figures", type=pathlib.Path)
    parser.add_argument("ffmpeg")
    parser.add_argument("--report", type=pathlib.Path)
    parser.add_argument("--videos", type=pathlib.Path)
    parser.add_argument("--video-ffmpeg", help="an ffmpeg with libx264 for the small videos")
    args = parser.parse_args()
    args.figures.mkdir(parents=True, exist_ok=True)
    report = json.loads((args.report or args.out / "report.json").read_text())
    for still in report["stills"]:
        motions = sorted({c["motion"] for c in still["clips"]})
        for motion in motions:
            figure(args.out, args.figures, args.ffmpeg, still["still"], motion)
            if args.videos:
                args.videos.mkdir(parents=True, exist_ok=True)
                video(args.out, args.videos, args.video_ffmpeg or args.ffmpeg, still["still"], motion,
                      still["height"] > still["width"])
        print(still["still"])
    return 0


if __name__ == "__main__":
    sys.exit(main())
