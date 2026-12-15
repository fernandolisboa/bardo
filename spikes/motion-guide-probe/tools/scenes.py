"""Writes the five test scenes of spike #606 as motion-guide JSON.

starter.json repeats the reference repository's starter film exactly (keys
on every frame where its motion is a formula). alpine.json is the
reference's alpine film redrawn with the JSON's shapes only (boxes, balls,
tubes): its hand-made hulls and folded ridges become balls and pyramids,
so it is an approximation, which is itself a finding. The other three are
Bardo's: a person walking to a door, a product turning, a reveal through
fog. Run: python tools/scenes.py scenes
"""
import json, math, sys
from pathlib import Path

FMT = "bardo.motion-guide/1"
r3 = lambda v: [round(x, 6) for x in v]


def key(at, pos, rot=None, size=None, ease=None):
    k = {"at": at, "position": r3(pos)}
    if rot is not None:
        k["rotation"] = r3(rot)
    if size is not None:
        k["size"] = r3(size)
    if ease:
        k["ease"] = ease
    return k


def cam(at, pos, target, lens, roll=0.0, ease=None):
    k = {"at": at, "position": r3(pos), "target": r3(target), "lens": lens}
    if roll:
        k["roll"] = round(roll, 6)
    if ease:
        k["ease"] = ease
    return k


def shape(name, kind, group, color, keys, **more):
    s = {"name": name, "kind": kind, "group": group, "color": color}
    s.update(more)
    s["keys"] = keys
    return s


def starter():
    fps = 24
    def ball_at(f):
        t = f / fps
        x = -4.8 + 2.4 * t
        ph = math.fmod(t, 0.8) / 0.8
        return x, [x, 0.48 + 3.136 * ph * (1 - ph), 0]
    ball = []
    for f in range(96):
        x, c = ball_at(f)
        ball.append(key(f, c, [0, 0, math.degrees(-x / 0.48)], [0.48] * 3 if f == 0 else None))
    track = []
    for local in range(48):
        x, c = ball_at(48 + local)
        tgt = [c[i] + (([x, 1, 0])[i] - c[i]) * 0.7 for i in range(3)]
        track.append(cam(local, [x + 0.45, 0.46, 2.8], tgt, 41))
    return {
        "format": FMT, "fps": fps,
        "shots": [
            {"name": "Wide", "frames": 48, "camera": [cam(0, [-2.8, 1.2, 7], [-2.25, 1, 0], 34), cam(47, [-0.8, 1.2, 7], [-2.25, 1, 0], 34)]},
            {"name": "Track", "frames": 48, "camera": track},
        ],
        "shapes": [
            shape("ground", "box", "ground", "#b6b3a1", [key(0, [0, -0.1, 0], size=[80, 0.2, 50])]),
            shape("posts", "box", "set", "#557282", [key(0, [-12, 1.5, -3], size=[0.35, 3, 0.3])], repeat={"count": 25, "offset": [1, 0, 0]}),
            shape("ball", "ball", "lead", "#e75a27", ball, detail=16),
        ],
    }


def alpine():
    frames, tau = 120, 2 * math.pi
    def noise(i):
        i &= 0xFFFFFFFF
        i ^= i >> 16; i = (i * 0x7feb352d) & 0xFFFFFFFF
        i ^= i >> 15; i = (i * 0x846ca68b) & 0xFFFFFFFF
        i ^= i >> 16
        return i / 4294967296.0
    cams, plane, spinner = [], [], []
    for f in list(range(0, frames, 4)) + [frames - 1]:
        u = f / frames; a = tau * u
        cams.append(cam(f, [0, 1.35, 15.25], [0, 0.36, 0], 38, math.degrees(0.025 * math.sin(a))))
        centre = [0.55 + 0.42 * math.sin(a), 0.21 + 0.31 * math.cos(a), 0.53 * math.sin(a)]
        bank = 0.31 + 0.21 * math.sin(a)
        rot = [math.degrees(bank), math.degrees(-0.63 - 0.12 * math.cos(a)), math.degrees(0.085 - 0.048 * math.sin(a))]
        plane.append(key(f, centre, rot, [3.0, 0.5, 0.52] if f == 0 else None))
    # The spinner turns 125 radians per loop of the film; keys every frame
    # keep its blades from interpolating the long way round.
    for f in range(frames):
        spinner.append(key(f, [2.4, 0.035, 0], [math.degrees(tau * f / frames * 125) % 360, 0, 0], [0.12, 0.34, 0.34] if f == 0 else None, "hold"))
    shapes = [
        shape("sun", "ball", "backdrop", "#fffada", [key(0, [34, 5.6, -142], size=[16.5, 16.5, 0.5])], unlit=True, detail=24),
    ]
    tops = [3, 8, -3, 1, -8, -4, -9, -1, 8, 0]
    for i in range(10):
        h = 38 + tops[i]
        shapes.append(shape(f"far peak {i}", "box", "backdrop", "#749eae",
                            [key(0, [(i - 4.4) * 16, -38 + h / 2, -98 - (i % 3) * 5], [0, 10 * (noise(i + 81) - 0.5), 0], [80, h, 22])], taper=[0, 0]))
    for k in range(3):
        i0 = next(i for i in range(-4, 7) if (i + 6) % 3 == k)
        h = 22.4 + noise(k + 9) * 6
        shapes.append(shape(f"ridge {k}", "box", "set", "#375d7c",
                            [key(0, [i0 * 17, -29 + h / 2, -45 - k * 2], size=[62, h, 18]), key(frames - 1, [i0 * 17 - 51 * (frames - 1) / frames, -29 + h / 2, -45 - k * 2])],
                            taper=[0, 0], repeat={"count": 4, "offset": [51, 0, 0]}))
    shapes.append(shape("valley wall", "box", "set", "#294368", [key(0, [0, -32.5, -68], size=[160, 19, 0.2])], unlit=True))
    for k in range(3):
        i0 = next(i for i in range(-4, 7) if (i + 6) % 3 == k)
        h = 18.45 + noise(77 + k) * 4.1
        shapes.append(shape(f"hill {k}", "box", "set", "#173554",
                            [key(0, [i0 * 10 - 2, -25 + h / 2, -11 - k], size=[66, h, 8]), key(frames - 1, [i0 * 10 - 2 - 30 * (frames - 1) / frames, -25 + h / 2, -11 - k])],
                            taper=[0, 0], repeat={"count": 4, "offset": [30, 0, 0]}))
    for k in range(3):
        x0 = (-45 + k) * 0.32
        shapes.append(shape(f"forest {k}", "box", "set", "#0b2034",
                            [key(0, [x0, -5.6, -6], size=[0.72, 1.4 + 0.3 * k, 0.4]), key(frames - 1, [x0 - 80 * 0.32 * (frames - 1) / frames, -5.6, -6])],
                            unlit=True, taper=[0, 0], repeat={"count": 60, "offset": [0.96, 0, 0]}))
    shapes.append(shape("forest floor", "box", "set", "#0b2034", [key(0, [0, -7.7, -6], size=[120, 3, 0.4])], unlit=True))
    shapes += [
        shape("fuselage", "ball", "lead", "#ff511b", plane, detail=14),
        shape("canopy", "ball", "lead", "#1a2840", [key(0, [0.3, 0.4, 0], size=[0.9, 0.3, 0.36])], parent="fuselage", detail=14),
        shape("wings", "box", "lead", "#ff511b", [key(0, [0.1, -0.18, 0], size=[1.8, 0.07, 8.8])], parent="fuselage"),
        shape("wing tips", "box", "lead", "#fff3cc", [key(0, [0.0, -0.17, 0], size=[1.5, 0.08, 7.2])], parent="fuselage"),
        shape("tailplane", "box", "lead", "#e54b20", [key(0, [-2.7, 0.15, 0], size=[0.8, 0.05, 2.8])], parent="fuselage", unlit=True),
        shape("fin", "box", "lead", "#c63118", [key(0, [-2.75, 0.85, 0], size=[0.6, 1.3, 0.06])], parent="fuselage", unlit=True),
        shape("spinner", "tube", "lead", "#1a2840", spinner, parent="fuselage", detail=12),
    ]
    for i in range(3):
        th = tau * i / 3
        shapes.append(shape(f"blade {i}", "box", "lead", "#1a2840",
                            [key(0, [0, 0.78 * math.cos(th), 0.78 * math.sin(th)], [math.degrees(th), 0, 0], [0.05, 1.1, 0.14])], parent="spinner"))
    # The spinner tube runs along y; lay it along the plane's nose.
    for k in shapes[-4]["keys"]:
        k["rotation"][2] = 90
    return {
        "format": FMT, "fps": 24,
        "world": {"sky_low": [255, 216, 169], "sky_high": [-168, 107, 222], "sun": [0.57, 0.97, 0.35], "fog": 230},
        "shots": [{"name": "Alpine pass", "frames": frames, "shadows": False, "camera": cams}],
        "shapes": shapes,
    }


def person(name, keys_hips, swing_frames, colour="#ffcb6c"):
    """A greybox person: hips carry torso, head, arms and legs."""
    legs, arms = [], []
    for i, f in enumerate(swing_frames):
        s = 25 if i % 2 == 0 else -25
        legs.append((f, s))
    out = [shape(f"{name} hips", "box", "lead", colour, keys_hips),
           shape(f"{name} torso", "box", "lead", colour, [key(0, [0, 0.38, 0], size=[0.42, 0.62, 0.24])], parent=f"{name} hips"),
           shape(f"{name} head", "ball", "lead", colour, [key(0, [0, 0.5, 0], size=[0.12, 0.15, 0.13])], parent=f"{name} torso", detail=12)]
    for side, sign in (("left", -1), ("right", 1)):
        hip = [key(f, [0.11 * sign, -0.05, 0], [s * sign, 0, 0], [0.06, 0.06, 0.06] if j == 0 else None, "smooth") for j, (f, s) in enumerate(legs)]
        out.append(shape(f"{name} {side} hip", "ball", "lead", colour, hip, parent=f"{name} hips", detail=6))
        out.append(shape(f"{name} {side} leg", "tube", "lead", colour, [key(0, [0, -0.45, 0], size=[0.075, 0.9, 0.06])], parent=f"{name} {side} hip"))
        sh = [key(f, [0.27 * sign, 0.27, 0], [-s * sign, 0, 0], [0.05, 0.05, 0.05] if j == 0 else None, "smooth") for j, (f, s) in enumerate(legs)]
        out.append(shape(f"{name} {side} shoulder", "ball", "lead", colour, sh, parent=f"{name} torso", detail=6))
        out.append(shape(f"{name} {side} arm", "tube", "lead", colour, [key(0, [0, -0.33, 0], size=[0.055, 0.66, 0.045])], parent=f"{name} {side} shoulder"))
    return out


def walk_door():
    start, door = [-5.0, 0.95, 2.0], [-0.3, 0.95, -3.2]
    heading = math.degrees(math.atan2(door[0] - start[0], door[2] - start[2]))
    stop = 130
    hips = [key(0, start, [0, heading, 0], [0.38, 0.2, 0.22], "smooth"), key(stop, door, [0, heading, 0]), key(150, door, [0, 180, 0])]
    swings = list(range(0, stop + 1, 9))
    def at(f):
        u = min(1, f / stop); u = u * u * (3 - 2 * u)
        return [start[i] + (door[i] - start[i]) * u for i in range(3)]
    follow = []
    for local in range(0, 48, 8):
        p = at(72 + local)
        follow.append(cam(local, [p[0] + 2.0, 1.5, p[2] + 2.4], [p[0], 1.35, p[2]], 35))
    p = at(119); follow.append(cam(47, [p[0] + 2.0, 1.5, p[2] + 2.4], [p[0], 1.35, p[2]], 35))
    shapes = [
        shape("ground", "box", "ground", "#9a9c8c", [key(0, [0, -0.1, 0], size=[60, 0.2, 40])]),
        shape("wall left", "box", "set", "#7d8b94", [key(0, [-3.25, 1.5, -4], size=[5.5, 3, 0.25])]),
        shape("wall right", "box", "set", "#7d8b94", [key(0, [3.25, 1.5, -4], size=[5.5, 3, 0.25])]),
        shape("lintel", "box", "set", "#7d8b94", [key(0, [0, 2.6, -4], size=[1.0, 0.8, 0.25])]),
        shape("hinge", "box", "prop", "#4a3b2f", [key(0, [-0.5, 1.1, -3.95], [0, 0, 0], [0.04, 2.2, 0.04], "smooth"), key(stop + 4, [-0.5, 1.1, -3.95], [0, 0, 0], ease="smooth"), key(160, [-0.5, 1.1, -3.95], [0, -100, 0])]),
        shape("door", "box", "prop", "#8a5a3b", [key(0, [0.47, 0, 0], size=[0.9, 2.15, 0.05])], parent="hinge"),
        shape("knob", "ball", "prop", "#d8c27a", [key(0, [0.33, -0.05, 0.06], size=[0.04, 0.04, 0.04])], parent="door", detail=6),
    ] + person("walker", hips, swings)
    return {
        "format": FMT, "fps": 24,
        "shots": [
            {"name": "Wide", "frames": 72, "camera": [cam(0, [3.5, 2.2, 8], [-3, 1, 0], 28, ease="smooth"), cam(71, [3.0, 2.0, 7.5], [-1.5, 1, -1.5], 28)]},
            {"name": "Follow", "frames": 48, "camera": follow},
            {"name": "Door", "frames": 48, "camera": [cam(0, [1.3, 1.65, 0.3], [-0.2, 1.3, -4], 40, ease="smooth"), cam(47, [1.0, 1.6, -0.6], [-0.2, 1.25, -4], 40)]},
        ],
        "shapes": shapes,
    }


def product_turn():
    total = 144
    shapes = [
        shape("floor", "box", "ground", "#d9d4cb", [key(0, [0, -0.1, 0], size=[30, 0.2, 30])]),
        shape("backdrop", "box", "backdrop", "#e8e3da", [key(0, [0, 3, -4], size=[12, 6, 0.2])]),
        shape("turntable", "tube", "set", "#3c4148", [key(0, [0, 0.05, 0], [0, 0, 0], [0.7, 0.1, 0.7], "linear"), key(total - 1, [0, 0.05, 0], [0, 360, 0])], detail=32),
        shape("bottle", "box", "prop", "#2e6f8e", [key(0, [0, 0.5, 0], [0, 0, 0], [0.3, 0.8, 0.3]), key(total - 1, [0, 0.5, 0], [0, 360, 0])]),
        shape("shoulder", "box", "prop", "#2e6f8e", [key(0, [0, 0.48, 0], size=[0.3, 0.16, 0.3])], parent="bottle", taper=[0.4, 0.4]),
        shape("cap", "tube", "prop", "#c9b27c", [key(0, [0, 0.6, 0], size=[0.07, 0.1, 0.07])], parent="bottle", detail=16),
        shape("label", "box", "prop", "#f2efe8", [key(0, [0, -0.02, 0.152], size=[0.26, 0.3, 0.01])], parent="bottle"),
    ]
    return {
        "format": FMT, "fps": 24,
        "world": {"sky_low": [235, 230, 222], "sky_high": [200, 196, 190], "sun": [0.4, 0.9, 0.6], "fog": 60},
        "shots": [
            {"name": "Turn", "frames": 96, "camera": [cam(0, [0, 1.0, 3.4], [0, 0.55, 0], 50, ease="smooth"), cam(95, [0, 0.9, 2.5], [0, 0.55, 0], 50)]},
            {"name": "Detail", "frames": 48, "camera": [cam(0, [0.7, 1.15, 1.2], [0, 1.0, 0], 85, ease="smooth"), cam(47, [-0.3, 1.1, 1.3], [0, 0.98, 0], 85)]},
        ],
        "shapes": shapes,
    }


def fog_reveal():
    shapes = [
        shape("ground", "box", "ground", "#8d9196", [key(0, [0, -0.1, 0], size=[60, 0.2, 120])]),
        shape("left pillars", "box", "set", "#5d6670", [key(0, [-3, 2.5, 36], size=[0.6, 5, 0.6])], repeat={"count": 9, "offset": [0, 0, -4]}),
        shape("right pillars", "box", "set", "#5d6670", [key(0, [3, 2.5, 36], size=[0.6, 5, 0.6])], repeat={"count": 9, "offset": [0, 0, -4]}),
        shape("plinth", "box", "set", "#6f6a62", [key(0, [0, 0.75, 0], size=[4, 1.5, 4])]),
        shape("monument", "box", "lead", "#c9c2b0", [key(0, [0, 5, 0], size=[1.6, 7, 1.6])], taper=[0.45, 0.45]),
        shape("crown", "ball", "lead", "#e2d6a8", [key(0, [0, 9.1, 0], size=[0.6, 0.6, 0.6])], detail=16),
        shape("drift", "box", "fx", "#b8bec6", [key(0, [-8, 0.6, 18], size=[6, 1.2, 0.2]), key(191, [6, 0.6, 18])], unlit=True),
    ]
    return {
        "format": FMT, "fps": 24,
        "world": {"sky_low": [176, 182, 188], "sky_high": [120, 128, 138], "sun": [0.3, 0.6, -0.7], "fog": 30},
        "shots": [
            {"name": "Approach", "frames": 120, "fog": 9, "shadows": False,
             "camera": [cam(0, [0, 1.6, 44], [0, 3.5, 0], 32, ease="smooth"), cam(119, [0, 1.6, 13], [0, 4, 0], 32)]},
            {"name": "Reveal", "frames": 72, "fog": 32,
             "camera": [cam(0, [3, 0.8, 9], [0, 5, 0], 24, ease="smooth"), cam(71, [1.5, 3.2, 6.5], [0, 6, 0], 24)]},
        ],
        "shapes": shapes,
    }


if __name__ == "__main__":
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "scenes")
    out.mkdir(exist_ok=True)
    for name, make in [("starter", starter), ("alpine", alpine), ("walk-door", walk_door), ("product-turn", product_turn), ("fog-reveal", fog_reveal)]:
        (out / f"{name}.json").write_text(json.dumps(make(), indent=1) + "\n", encoding="utf-8")
        print(out / f"{name}.json")
