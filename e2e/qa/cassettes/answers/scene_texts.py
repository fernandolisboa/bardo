#!/usr/bin/env python3
"""Writes what the models say in the journeys of Scenes: `scenes/*.http` and `../scenes.toml`.

    python3 e2e/qa/cassettes/answers/scene_texts.py

As `texts.py`, whose writers it uses: plans, checks, the chat of a scene and
custom scenes, about the videos of the showcase and the states in
`e2e/qa/states`.
"""

import json
import re
from pathlib import Path

import texts

HERE = Path(__file__).resolve().parent

CALLS = {
    "scene plan": ("You plan the visuals of a faceless YouTube video", "scenes"),
    "scene plan with composed scenes": ("You plan the visuals of a faceless YouTube video", "scenes/items/properties/composed"),
    "scene plan of an ad": ("You plan the visuals of a short video ad", "scenes/items/properties/product_image"),
    "check of a scene plan": ("You read the plan of a video", "findings/items/properties/scene"),
    "check of pictures": ("You look over the still pictures", "findings/items/properties/picture"),
    "chat of a scene": ("You help the user adjust one scene", "options"),
    "page of a custom scene": ("Write the page that shows", "page"),
    "page of a custom scene, changed": ("Change the page in <page>", "page"),
    "check of a custom scene": ("was written under the contract above and filmed", "right"),
    "motion guide": ("You write motion guides for a video model", None),
    "check of a motion guide": ("You check a motion guide you wrote", "fits"),
    "prompt of a performed take": ("You write the prompt a video model makes one take", "prompt"),
    "post texts": ("You write the post text for a faceless", "posts"),
}

# Of the journeys of the cast, the objects and the motion guides.
CALLS.update({
    "answer about Bardo": ("You answer questions about how to use Bardo", None),
    "motion guide": ("You write motion guides for a video model", None),
    "check of a motion guide": ("You check a motion guide you wrote", "fits"),
})


# The narration of "The probe that never came back" has five sentences.

NO_CAMERA = {"position": "", "lens": "", "move": "", "learns": ""}


def scene(first, prompt, motion="Slow push in", camera=None, **more):
    return {"first_sentence": first, "place": -1, "prompt": prompt, "cast": [], "motion": motion, "objects": [], "props": [],
            "continues": False, "camera": camera or NO_CAMERA, **more}


ENGINEER = {"name": "the engineer", "description": "a woman of about fifty with grey hair in a bun, round glasses, a thin face, a beige cardigan over a white blouse"}
ROOM = {"name": "the control room", "description": "a low control room of 1977 at night: two rows of consoles with round green screens, a wall clock, one desk lamp"}
MUG = {"name": "the blue mug", "description": "a squat enamel mug, 9 cm tall, cobalt blue with a white rim and a chip on the handle"}

PROBE = {
    "story": "A probe leaves Earth, falls silent, and an engineer who never stops listening hears it again beside her blue mug.",
    "cast": [ENGINEER], "places": [ROOM], "props": [MUG],
    "scenes": [
        scene(0, "A small probe rising over a dark launch pad, wide, from the ground", "The camera tilts up slowly",
              {"position": "low, on the pad", "lens": "24 mm", "move": "tilt up", "learns": "how small the probe is"}),
        scene(1, "The probe seen from behind with Mars small beyond its antenna", "Slow push in",
              {"position": "behind the probe", "lens": "50 mm", "move": "slow push in", "learns": "how far it has come"}),
        scene(2, "the engineer leans over a round green screen that goes flat, the blue mug by her hand", "She leans closer",
              {"position": "at her shoulder", "lens": "35 mm", "move": "static", "learns": "the signal is gone"}, cast=[0], props=[0], place=0),
        scene(3, "the engineer alone at the consoles with headphones on, the blue mug steaming beside her", "Steam rises from the mug",
              {"position": "across the room", "lens": "35 mm", "move": "slow push in", "learns": "she has not given up"}, cast=[0], props=[0], place=0,
              continues=True),
        scene(4, "the engineer turns to the window at dawn, the blue mug in both hands, a thin line moving on the screen", "She lifts her head",
              {"position": "at the window", "lens": "50 mm", "move": "static", "learns": "the voice is back"}, cast=[0], props=[0], place=0),
    ],
}
PROBE_AGAIN = {
    "story": "The same journey told from the sky: the probe alone, then the dish that hears it.",
    "cast": [], "places": [], "props": [],
    "scenes": [
        scene(0, "A bright trail over a flat horizon at dusk, seen from a field", "The trail grows"),
        scene(1, "The red edge of Mars filling the lower third of a black sky", "Slow pan to the right"),
        scene(2, "A paper chart with a line that runs flat, close", "The paper moves"),
        scene(3, "A large dish under a field of stars, two lit windows at its foot", "The stars turn slowly"),
        scene(4, "The same dish at sunrise, dew on its rim", "The sun comes up"),
    ],
}


def number(value, cue, **more):
    return {"design": "key_number", "title": "", "title_cue_words": "", "prefix": "", "value": value, "unit": "", "grouping": False, "count": False,
            "cue_words": cue, "entry": 0, "caption": "", "footnote": "", **more}


# A year, a comparison and a quotation that hold, a number nobody says and a
# design Bardo does not have.
STATION_COMPOSED = {
    "story": "Figures tell where the probe is, and a quotation tells why it mattered.",
    "cast": [], "places": [], "props": [],
    "scenes": [
        scene(0, "A small probe on a launch pad at night, wide", composed=number("1977", "in 1977", title="The launch")),
        scene(1, "The probe far past the last planet, a thin line behind it", composed={
            "design": "comparison", "title": "How far they are", "title_cue_words": "", "unit": "billion km", "grouping": True,
            "items": [{"label": "The first", "value": "24.9", "cue_words": "24.9 billion", "entry": 0},
                      {"label": "The second", "value": "20.8", "cue_words": "the second", "entry": 0}], "footnote": ""}),
        scene(3, "A man in a turtleneck before a wall of stars, seen from behind", composed={
            "design": "quote", "text": "We are made of star stuff", "cue_words": "we are made", "by": "Carl Sagan", "role": "",
            "by_cue_words": "Sagan", "entry": 0, "footnote": ""}),
        scene(4, "A dish turning under the stars", composed=number("160", "", unit="bits per second", grouping=True, count=True)),
        scene(5, "An antenna field at sunrise", composed={
            "design": "pie_chart", "title": "Listening", "title_cue_words": "", "subtitle": "", "subtitle_cue_words": "", "footnote": ""}),
    ],
}


def character(poses, **more):
    return {"design": "character", "character": 1, "poses": [{"cue_words": cue, "pose": pose} for cue, pose in poses], "title": "",
            "title_cue_words": "", "lines": [], **more}


# One that holds, at a place of the World; one with a pose the sheet lacks;
# one with a year nobody says.
PROBE_CHARACTER = {
    "story": "Captain Vega tells of the probe from the bridge of her ship.",
    "cast": [], "places": [{"name": "The bridge", "description": "the bridge of an old ship"}], "props": [],
    "scenes": [
        scene(0, "A small probe on a launch pad at night, wide", place=0, composed=character(
            [("", "rest"), ("small probe", "explain")], title="A small probe", title_cue_words="small probe",
            lines=[{"text": "Left in 1977", "cue_words": "1977", "entry": 0}])),
        scene(1, "The probe passing the red disc of Mars"),
        scene(2, "An old oscilloscope with a line that runs flat", composed=character([("", "rest"), ("grew faint", "doubt")])),
        scene(3, "A dish turning under the stars", place=0),
        scene(4, "An antenna field at sunrise", composed=character(
            [("", "rest")], lines=[{"text": "Heard in 1994", "cue_words": "antennas", "entry": 0}])),
    ],
}

# The ad of the state `ad-narrated`, of five sentences.
LAMP = {
    "story": "A desk that felt like an office at night turns into a small warm world around a lamp.",
    "cast": [], "places": [], "props": [],
    "scenes": [
        scene(0, "A bare desk at night under a hard white light, wide", kind="drawn", product_image=-1),
        scene(1, "A hand turning the ring of the lamp, the light falling on an open notebook", kind="product_in_use", product_image=-1),
        scene(2, "The lamp alone", kind="product_shot", product_image=0),
        scene(3, "The lamp from the side", kind="product_shot", product_image=1),
        scene(4, "The lamp and the call to action", kind="end_card", product_image=0),
    ],
}


# --- Characters, objects, sheets and motion guides (#1048) ---

HEADPHONES = {"name": "the headphones", "description": "heavy black headphones of the seventies with a coiled grey cord and a dent in the left cup"}
NOTEBOOK = {"name": "the notebook", "description": "a thick green notebook with a cloth spine and a pencil tied to it with string"}
RADIO = {"name": "the radio", "description": "a small cream radio with one round dial and a bent antenna"}
CLOCK = {"name": "the wall clock", "description": "a round white wall clock with black hands and a crack at the two"}
COMPASS = {"name": "Brass compass", "description": "a brass compass"}


def told_by_her(story, props, shown, **more):
    """The engineer's story with `props`, each scene showing those of `shown`."""
    scenes = [
        scene(0, "A small probe rising over a dark launch pad, wide, from the ground", "The camera tilts up slowly"),
        scene(1, "The probe seen from behind with Mars small beyond its antenna"),
        scene(2, "the engineer leans over a round green screen that goes flat", "She leans closer", cast=[0], place=0),
        scene(3, "the engineer alone at the consoles at night", "She writes something down", cast=[0], place=0),
        scene(4, "the engineer turns to the window at dawn, a thin line moving on the screen", "She lifts her head", cast=[0], place=0),
    ]
    for at, numbers in shown.items():
        scenes[at]["props"] = numbers
    for at, numbers in more.get("fixed", {}).items():
        scenes[at]["objects"] = numbers
    return {"story": story, "cast": [ENGINEER], "places": [ROOM], "props": props, "scenes": scenes}


# Five things that come back, one more than a video keeps, and four of them
# in one scene, one more than a scene is drawn with.
MANY_OBJECTS = told_by_her("An engineer listens for years, with the same few things on her desk.",
                           [MUG, HEADPHONES, NOTEBOOK, RADIO, CLOCK], {2: [0, 1], 3: [0, 1, 2, 3], 4: [0, 2, 3, 4]})
# The compass is an object of the World that the video picked: named again
# among the objects that come back, and by its number in the third scene.
WITH_COMPASS = told_by_her("An engineer keeps a compass beside her mug, and finds her way back to a lost probe.",
                           [COMPASS, MUG], {2: [1], 3: [0, 1], 4: [0]}, fixed={2: [1]})

# The ad again, with an object of its own that comes back beside the product.
LAMP_WITH_NOTEBOOK = {**LAMP, "props": [{"name": "the open notebook", "description": "an open notebook with cream pages and a red ribbon"}],
                      "scenes": [{**one, "props": [0]} if at < 2 else one for at, one in enumerate(LAMP["scenes"])]}

# The character plan with ten scenes of hers, over ten sentences.
TEN_CHARACTERS = {
    "story": "Captain Vega tells the whole story herself.",
    "cast": [], "places": [], "props": [],
    "scenes": [scene(at, f"The captain at her console, moment {at + 1}", composed=character([("", "rest" if at % 2 else "explain")])) for at in range(10)],
}


def two_poses_guide(first, second):
    """A launch in two shots: wide, then close on the probe; `first` and `second` are the camera's lenses."""
    key = lambda at, position, target, lens, **more: {"at": at, "position": position, "target": target, "lens": lens, **more}
    still = lambda position, size: [{"at": 0, "position": position, "size": size}]
    return {
        "format": "bardo.motion-guide/1", "fps": 24,
        "world": {"sky_low": [150, 156, 166], "sky_high": [70, 78, 96], "sun": [0.4, 0.8, 0.5]},
        "shots": [
            {"name": "Launch pad", "frames": 60, "camera": [key(0, [0, 1.2, 15], [0, 3, 0], first, ease="smooth"), key(59, [0, 1.2, 12], [0, 5, 0], first)]},
            {"name": "The probe", "frames": 48, "camera": [key(0, [3, 7, 6], [0, 7.4, 0], second), key(47, [2, 9, 5], [0, 9.6, 0], second)]},
        ],
        "shapes": [
            {"name": "ground", "kind": "box", "group": "ground", "color": "#7c8088", "keys": still([0, -0.1, 0], [60, 0.2, 60])},
            {"name": "tower", "kind": "box", "group": "set", "color": "#9a5a4a", "keys": still([-2.2, 3.5, -1], [0.8, 7, 0.8])},
            {"name": "rocket", "kind": "tube", "group": "lead", "color": "#e8e8e4",
             "keys": [{"at": 0, "position": [0, 2.6, 0], "size": [0.7, 5, 0.5]}, {"at": 107, "position": [0, 5.6, 0]}]},
            {"name": "probe", "kind": "box", "group": "lead", "color": "#d8a648", "keys": [{"at": 0, "position": [0, 5.5, 0], "size": [1, 0.8, 1]}, {"at": 107, "position": [0, 8.5, 0]}]},
            {"name": "dish", "kind": "ball", "group": "lead", "color": "#f4f4f0", "keys": [{"at": 0, "position": [0, 6.2, 0], "size": [0.9, 0.3, 0.9]}, {"at": 107, "position": [0, 9.2, 0]}]},
        ],
    }


GUIDE = two_poses_guide(28, 50)
# An answer of Ask Bardo whose step points at the motion guide of a scene.
WHERE_GUIDE = {"kind": "answer", "reply": "On the clip of a scene, under Motion guide.", "steps": [
    {"text": "Open a scene on the Clips stage and make its motion guide.", "place": "videos/clips", "anchor": "clip-motion-guide"}],
    "sources": ["clips#motion-guide"], "look": []}
FITS = {"fits": True, "note": "", "guide": ""}


def note(at, kind, weight, what, why, mend, **more):
    return {**at, "kind": kind, "weight": weight, "what": what, "why": why, "mend": mend, **more}


def on(number, other=0):
    return {"scene": number, "other": other}


# The state `plan-ten` has ten scenes: the third is composed, the seventh found media.
PLAN_TEN = {"findings": [
    note(on(1), "not_the_scene", "serious", "The prompt shows an astronaut, and nobody flew on this mission.",
         "The first picture tells viewers what the story is about.", "Leave the astronaut out: the probe alone."),
    note(on(1), "hard_to_draw", "minor", "The year on the hull would be drawn as text.", "Drawn letters often come out wrong.",
         "Leave the year to the narration."),
    note(on(5, 4), "looks_alike", "serious", "The same dish from the same side as scene 4.", "Two like pictures in a row read as a cut that did nothing.",
         "Come close to the receiver at its center."),
    note(on(5), "hard_to_draw", "minor", "“A hundred technicians” is more people than a picture holds.", "The crowd comes out as melted faces.",
         "Show three of them."),
    note(on(9, 2), "two_ways", "minor", "The antenna is white here and gold in scene 2.", "It is the same probe.", "Say gold in both."),
]}
PLAN_MANY_FIRST = {"findings": [
    note(on(3), "not_the_scene", "serious", "The prompt shows a city, and the narration is about the sea.", "A viewer takes it for another story.", "Show the waves."),
    note(on(12, 11), "looks_alike", "minor", "Scene 11 from the same side.", "The cut would do nothing.", "Turn the camera around."),
]}
PLAN_MANY_REST = {"findings": [
    note(on(47), "hard_to_draw", "minor", "A page of handwriting to be read.", "It comes out as scribbles.", "Show the hand that writes."),
]}


def picture(number):
    return {"picture": number}


# Of eight scenes, the second with a new picture: six pictures, then three.
PICTURES_FIRST = {"findings": [
    note(picture(1), "wrong_count", "serious", "The probe has three antennas.", "It has one in every other scene.", "Leave one antenna."),
    note(picture(2), "out_of_place", "minor", "A flat screen stands on the desk.", "The scene is of 1977.", "Make it a rounded glass monitor."),
    note(picture(3), "broken_text", "minor", "The label on the dish spells nothing.", "Up close, viewers read it.", "Leave the dish with no label."),
]}
PICTURES_REST = {"findings": [
    note(picture(2), "broken_text", "minor", "The dial has letters that spell nothing.", "Up close, viewers read it and notice.", "Leave the dial with no letters."),
]}
NOTHING = {"findings": []}


# A scene with seven notes, beside one with a serious and a minor note.
FULL = [
    ("not_the_scene", "serious", "The dish points at the ground, and the narration follows the sky.", "The viewer sees it asleep.", "Raise the dish."),
    ("looks_alike", "serious", "The same dish from the same side as scene 4.", "The cut does nothing.", "Come close to the receiver at its center."),
    ("hard_to_draw", "minor", "“A hundred technicians” is more people than a picture holds.", "The crowd comes out as melted faces.", "Show three of them."),
    ("two_ways", "minor", "The coats are white here and grey in scene 8.", "They are the same people.", "Say grey in both."),
    ("hard_to_draw", "minor", "The consoles are to show readable numbers.", "Drawn figures often come out wrong.", "Leave the screens dark."),
    ("two_ways", "minor", "It is day here and night in the scene before.", "They sleep at night.", "Say night."),
    ("hard_to_draw", "minor", "A clock that reads ten past three.", "Hands come out anywhere.", "Turn the clock away."),
]
PLAN_FULL = {"findings": [*PLAN_TEN["findings"][:2], *(note(on(5, 4) if what == "looks_alike" else on(5), what, *rest) for what, *rest in FULL)]}
PICTURES_FULL = {"findings": [
    *PICTURES_FIRST["findings"],
    *(note(picture(5), *rest) for rest in [
        ("wrong_count", "serious", "The man in front has six fingers.", "The hand is in the light.", "Give it five fingers."),
        ("broken_text", "serious", "The sign over the door spells nothing.", "It is the largest thing in the picture.", "Leave the door with no sign."),
        ("out_of_place", "minor", "A laptop stands on the second console.", "The scene is of 1977.", "Take the laptop away."),
        ("broken_text", "minor", "The badge on the coat has letters that are none.", "It shows up close.", "Leave the coat with no badge."),
        ("wrong_count", "minor", "The chair has five legs.", "It is a small thing, and viewers find it.", "Give it four."),
        ("out_of_place", "minor", "A paper cup with a plastic lid.", "Those came later.", "Make it a mug."),
        ("out_of_place", "minor", "The lamp is a strip of small lights.", "It dates the room wrong.", "Make it a bulb under a shade."),
    ]),
]}

# The probe again, with a character of the World in two scenes.
CAPTAIN = {
    "story": "The captain follows the two probes from the ground.",
    "cast": [{"name": "Captain Vega", "description": "A woman in her forties, short silver hair, navy flight jacket"}], "places": [], "props": [],
    "scenes": [
        scene(0, "Captain Vega at a small window as a bright trail crosses the dusk", "The trail grows", cast=[0]),
        scene(1, "The red edge of Mars filling the lower third of a black sky", "Slow pan to the right"),
        scene(2, "A paper chart with a line that runs flat, close", "The paper moves"),
        scene(3, "Captain Vega beside a large dish under a field of stars", "The stars turn slowly", cast=[0]),
        scene(4, "The same dish at sunrise, dew on its rim", "The sun comes up"),
    ],
}
# The four sentences of `voices.py`'s WORTH, a scene to each.
WORTH = {
    "story": "A coin worth little is kept for a lifetime, and handed over in one afternoon.",
    "cast": [], "places": [], "props": [],
    "scenes": [
        scene(0, "A single coin on a dark wooden table, close", "Slow push in"),
        scene(1, "An old tin box left open by a window, a coin inside", "The light moves over it"),
        scene(2, "Two empty chairs at a small table in the late afternoon", "Slow pan to the right"),
        scene(3, "A street door closing, seen from inside", "The door closes"),
    ],
}

CHAT_EDIT = {"reply": "I can make the mug white and leave everything else as it is.", "kind": "proposal", "recommended": 0, "options": [
    {"kind": "edit_image", "instruction": "Make the mug on the table white. Keep the framing, the light and everything else as they are.",
     "prompt": "A small probe on a launch pad, archival photo, 1977, a white mug on the table in front", "motion": ""}]}
CHAT_EDIT_AGAIN = {"reply": "I can warm the light a little, as if the sun were about to rise.", "kind": "proposal", "recommended": 0, "options": [
    {"kind": "edit_image", "instruction": "Warm the light as before a sunrise. Keep the framing and everything else as they are.",
     "prompt": "A small probe on a launch pad before sunrise, archival photo, 1977", "motion": ""}]}
CHAT_QUESTION = {"reply": "Which cup do you mean: the one by the window or the one in her hands?", "kind": "question", "recommended": 0, "options": []}
CHAT_ANSWERED = {"reply": "The one by the window, then: I can make it a glass of water.", "kind": "proposal", "recommended": 0, "options": [
    {"kind": "edit_image", "instruction": "Turn the cup by the window into a glass of water. Keep the cup in her hands.",
     "prompt": "A small probe on a launch pad, archival photo, 1977, a glass of water by the window", "motion": ""}]}


# Custom scenes, over the first sentence: "In 1977 a small probe left Earth on a mission nobody expected to last."

def page(line, track, ends):
    """The Earth, the way out and the probe on it; `line` is what the last words bring."""
    return f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><style>
body{{margin:0;width:1080px;height:1920px;background:linear-gradient(var(--ground),var(--ground2))}}
svg{{position:absolute;inset:0}}
.t{{font-family:JetBrains Mono;font-weight:700;fill:var(--ink)}}
.l{{font-family:Barlow;font-weight:600;font-size:52px;fill:var(--ink)}}
.in{{animation:in .4s both}}
@keyframes in{{from{{opacity:0}}}}
.way{{stroke-dasharray:900;animation:way 1.2s both;animation-delay:var(--w5)}}
@keyframes way{{from{{stroke-dashoffset:900}}to{{stroke-dashoffset:0}}}}
</style></head><body><svg viewBox="0 0 1080 1920" width="1080" height="1920">
<circle cx="230" cy="1120" r="170" fill="var(--accent)" class="in" style="animation-delay:0s"/>
<text class="t in" x="90" y="420" style="font-size:170px;animation-delay:var(--w1)">1977</text>
<path class="way" d="{track}" stroke="var(--muted)" stroke-width="8" fill="none"/>
<g class="in" style="animation-delay:var(--w4)"><rect x="{ends[0] - 34}" y="{ends[1] - 24}" width="68" height="48" rx="8" fill="var(--ink)"/>
<path d="M{ends[0]} {ends[1] - 24}V{ends[1] - 90}" stroke="var(--ink)" stroke-width="8"/><circle cx="{ends[0]}" cy="{ends[1] - 96}" r="14" fill="var(--ink)"/></g>
<text class="l in" x="90" y="1400" style="animation-delay:var(--w6)">Earth</text>
<text class="l in" x="90" y="520" style="animation-delay:var(--w10)">{line}</text>
</svg></body></html>"""


YEAR = [{"number": "1977", "from": "narration", "entry": 0}]
FIRST_PAGE = page("Nobody expected it to last", "M230 1120C420 900 560 860 700 980", (880, 720))
SECOND_PAGE = page("Nobody expected it to last", "M230 1120C420 900 560 860 820 800", (880, 720))
RIGHT_PAGE = page("Nobody expected it to last", "M230 1120C420 900 560 760 880 720", (880, 720))
CHANGED_PAGE = page("Built to last four years", "M230 1120C420 900 560 760 880 720", (880, 720))


def written(text, numbers=YEAR):
    return {"cannot": "", "page": text, "numbers": numbers}


ACCEPTED = {"faults": [], "right": True, "page": "", "numbers": []}
JUDGED = {"faults": [], "right": True}


def refused(what, corrected):
    return {"faults": [{"what": what, "frame": 5}], "right": False, "page": corrected, "numbers": YEAR}


# Styles, models and the help menus over a video's stages.
# The three sentences of `SATELLITE`, the last two with the same person in the same place.
SATELLITE_PLAN = {
    "story": "A small satellite leaves for the edge of the map, and one engineer keeps listening for it.",
    "cast": [ENGINEER], "places": [ROOM], "props": [],
    "scenes": [
        scene(0, "A satellite the size of a car leaving the Earth behind, wide", "It drifts away slowly"),
        scene(1, "the engineer points at a white dish on a round green screen", "She leans closer", cast=[0], place=0),
        scene(2, "the engineer alone at the consoles with headphones on", "She closes her eyes", cast=[0], place=0, continues=True),
    ],
}
TAKE = {"prompt": "The person of @Image1 performs the take of @Video1: the same words, looks and gestures, facing the camera. Soft light, a plain dark background, the camera holds still."}

# A version of the probe for a channel in the same language and another country.
BRITISH = {"title": "The probe that never rang home", "sentences": [
    "In 1977 a small probe left Earth on a mission nobody reckoned would last.", "It crossed the orbit of Mars within a year.",
    "Then the signal grew faint.", "Engineers listened every night for a voice from the dark.",
    "Decades later, one quiet morning, the antennas heard it again."]}

def guide(frames):
    """The motion guide of the probe on its launch pad: wide, pushing in, then a cut to it from below as it rises."""
    def box(name, group, color, at, size, **more):
        return {"name": name, "kind": "box", "group": group, "color": color, "keys": [{"at": 0, "position": at, "size": size}], **more}
    low = frames // 3
    wide = frames - low
    def shot(name, long, start, end, targets, lens):
        return {"name": name, "frames": long, "camera": [{"at": at, "position": where, "target": target, "lens": lens}
                                                         for at, where, target in ((0, start, targets[0]), (long - 1, end, targets[1]))]}
    def rises(name, kind, color, at, size):
        up = [{"at": wide, "position": at, "ease": "smooth"}, {"at": frames - 1, "position": [at[0], at[1] + 3, at[2]]}]
        return {"name": name, "kind": kind, "group": "lead", "color": color, "keys": [{"at": 0, "position": at, "size": size}, *up]}
    return {
        "format": "bardo.motion-guide/1", "fps": 24,
        "shots": [shot("The pad", wide, [3, 1.7, 12], [1.5, 1.7, 7], [[0, 1.8, 0], [0, 1.8, 0]], 35),
                  shot("From below", low, [1.2, 0.4, 3.5], [1.2, 0.4, 3.5], [[0, 1.8, 0], [0, 4, 0]], 28)],
        "shapes": [box("ground", "ground", "#b6b3a1", [0, -0.1, 0], [60, 0.2, 40]),
                   box("pad", "set", "#8b929b", [0, 0.15, 0], [3, 0.3, 3]),
                   box("tower", "set", "#557282", [-1.6, 2.5, -0.6], [0.5, 5, 0.5]),
                   rises("body", "box", "#d8b98a", [0, 1.5, 0], [0.7, 2.2, 0.7]),
                   rises("probe", "ball", "#e75a27", [0, 2.9, 0], [0.45, 0.45, 0.45])],
    }

# The posts of one video, written again.
POSTS_AGAIN = {"posts": [
    {"network": network, "title": title, "other_titles": others, "description": "One photograph, two prints, and a place where a man used to stand.", "tags": ["space", "archives", "photographs"]}
    for network, title, others in (
        ("youtube", "The man who was cut out of the photo", ["A row of men with a gap in it", "Two prints of one photograph"]),
        ("tiktok", "", []), ("instagram_reels", "", []), ("x", "", []), ("kick", "The man who was cut out of the photo", []))
]}

# id, who answers, the call, what it says, and how long it takes when that matters.
ANSWERS = [
    ("scenes-plan", "claude", "scene plan", PROBE, 0),
    ("scenes-plan-again", "claude", "scene plan", PROBE_AGAIN, 0),
    ("scenes-plan-slow", "claude", "scene plan", PROBE_AGAIN, 15_000),
    ("scenes-plan-satellite", "claude", "scene plan", SATELLITE_PLAN, 0),
    # The first scene of "The probe that never came back": 6.461 s.
    ("motion-guide-probe", "claude", "motion guide", guide(156), 0),
    ("motion-guide-probe-check", "claude", "check of a motion guide", {"fits": True, "note": "", "guide": ""}, 0),
    ("scenes-plan-openai", "openai", "scene plan", PROBE, 0),
    ("scenes-plan-gemini", "gemini", "scene plan", PROBE_AGAIN, 0),
    ("scenes-plan-composed", "claude", "scene plan with composed scenes", STATION_COMPOSED, 0),
    ("scenes-plan-composed-openai", "openai", "scene plan with composed scenes", STATION_COMPOSED, 0),
    ("scenes-plan-character", "claude", "scene plan with composed scenes", PROBE_CHARACTER, 0),
    ("scenes-plan-captain", "claude", "scene plan with composed scenes", CAPTAIN, 0),
    ("scenes-plan-ad", "claude", "scene plan of an ad", LAMP, 0),
    ("scenes-plan-check", "claude", "check of a scene plan", PLAN_TEN, 0),
    ("scenes-plan-check-fine", "claude", "check of a scene plan", NOTHING, 0),
    ("scenes-plan-check-full", "claude", "check of a scene plan", PLAN_FULL, 0),
    ("scenes-pictures-check-full", "claude", "check of pictures", PICTURES_FULL, 0),
    ("scenes-plan-check-many", "claude", "check of a scene plan", PLAN_MANY_FIRST, 0),
    ("scenes-plan-check-many-slow", "claude", "check of a scene plan", PLAN_MANY_REST, 20_000),
    ("scenes-plan-check-many-rest", "claude", "check of a scene plan", PLAN_MANY_REST, 0),
    ("scenes-pictures-check", "claude", "check of pictures", PICTURES_FIRST, 0),
    ("scenes-pictures-check-rest", "claude", "check of pictures", PICTURES_REST, 0),
    ("scenes-pictures-check-rest-slow", "claude", "check of pictures", PICTURES_REST, 20_000),
    ("scenes-pictures-check-rest-lost", "claude", "check of pictures", PICTURES_REST, "lost"),
    ("scenes-pictures-check-fine", "claude", "check of pictures", NOTHING, 0),
    ("scenes-plan-check-many-lost", "claude", "check of a scene plan", PLAN_MANY_REST, "lost"),
    ("scene-chat-edit", "claude", "chat of a scene", CHAT_EDIT, 0),
    ("scene-chat-edit-again", "claude", "chat of a scene", CHAT_EDIT_AGAIN, 0),
    ("scene-chat-question", "claude", "chat of a scene", CHAT_QUESTION, 0),
    ("scene-chat-answered", "claude", "chat of a scene", CHAT_ANSWERED, 0),
    ("scene-chat-slow", "claude", "chat of a scene", CHAT_EDIT, 15_000),
    ("scene-chat-openai", "openai", "chat of a scene", CHAT_EDIT_AGAIN, 0),
    # A proposal with nothing proposed: no answer Bardo can use.
    ("scene-chat-openai-unusable", "openai", "chat of a scene", {"reply": "", "kind": "proposal", "recommended": 0, "options": []}, 0),
    ("scenes-plan-worth", "claude", "scene plan", WORTH, 0),
    ("posts-again", "claude", "post texts", POSTS_AGAIN, 0),
    ("scenes-version-british", "claude", "version", BRITISH, 0),
    ("custom-written", "claude", "page of a custom scene", written(RIGHT_PAGE), 0),
    ("custom-written-gemini", "gemini", "page of a custom scene", written(RIGHT_PAGE), 0),
    ("custom-written-wrong", "claude", "page of a custom scene", written(FIRST_PAGE), 0),
    ("custom-cannot", "claude", "page of a custom scene",
     {"cannot": "A map needs real coastlines and borders, and the page has no way to draw them true.", "page": "", "numbers": []}, 0),
    ("custom-changed", "claude", "page of a custom scene, changed", written(CHANGED_PAGE), 0),
    ("custom-right", "claude", "check of a custom scene", ACCEPTED, 0),
    ("custom-right-slow", "claude", "check of a custom scene", ACCEPTED, 20_000),
    ("custom-right-gemini", "gemini", "check of a custom scene", JUDGED, 0),
    ("custom-wrong", "claude", "check of a custom scene", refused("The line stops short of the probe.", SECOND_PAGE), 0),
    ("custom-wrong-again", "claude", "check of a custom scene", refused("The line still ends beside the probe and not at it.", RIGHT_PAGE), 0),
    ("take-prompt", "claude", "prompt of a performed take", TAKE, 0),
    ("custom-wrong-still", "claude", "check of a custom scene", refused("The probe covers the end of the line.", FIRST_PAGE), 0),
]

# Of the cast, the objects and the motion guides (#1048).
ANSWERS += [
    ("scenes-plan-objects", "claude", "scene plan", MANY_OBJECTS, 0),
    ("scenes-plan-ad-notebook", "claude", "scene plan of an ad", LAMP_WITH_NOTEBOOK, 0),
    ("scenes-plan-compass", "claude", "scene plan", WITH_COMPASS, 0),
    ("scenes-plan-characters", "claude", "scene plan with composed scenes", TEN_CHARACTERS, 0),
    ("guide-written", "claude", "motion guide", GUIDE, 0),
    ("guide-asked", "claude", "answer about Bardo", WHERE_GUIDE, 0),
    ("guide-fits", "claude", "check of a motion guide", FITS, 0),
]


# Pictures that take their time, and one the provider never heard of.
PICTURE = """[[cassette]]
id = "{name}"
call = "Gemini picture on Nano Banana 3, {how}"
origin = "written"
capture = false
why_not_captured = "{why}"

[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/models/gemini-nano-banana-3:generateContent"
{answer}"""
DRAWN = """answer = "crates/ai/tests/fixtures/gemini/generate-image-nano-banana-3.http"
media = { file = "e2e/qa/cassettes/media/picture-tall.png", at = "/candidates/0/content/parts/2/inlineData/data" }
"""
PICTURES = [
    ("scenes-picture-tall", "upright", "same call as Nano Banana 3, with an upright picture", DRAWN),
    ("scenes-picture-slow", "slowly", "how long a live call takes cannot be chosen", DRAWN + "wait_ms = 20000\n"),
    ("scenes-picture-unreachable", "out of reach", "a failure: a live call cannot be made to fail this way", 'fails = "not-sent"\n'),
]

# Pictures told by what their prompt asks for: who and what comes back alone,
# and the scenes that show them. `draw_cast.py` draws them.
DRAWN_FOR = """[[cassette]]
id = "{name}"
call = "Gemini picture on Nano Banana 3, of {what}"
origin = "written"
capture = false
why_not_captured = "same call as Nano Banana 3, with the picture of a journey"

[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/models/gemini-nano-banana-3:generateContent"
body = {{ "/contents/0/parts/0/text" = {{ contains = "{says}" }} }}
answer = "crates/ai/tests/fixtures/gemini/generate-image-nano-banana-3.http"
media = {{ file = "e2e/qa/cassettes/media/{file}.png", at = "/candidates/0/content/parts/2/inlineData/data" }}
"""
FIGURE = """[[cassette]]
id = "cast-captain"
call = "Gemini figure on a clear background, a captain whole"
origin = "written"
capture = false
why_not_captured = "same call as gemini-figure, with the picture of a journey"

[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/interactions"
body = { "/model" = "gemini-nano-banana-3", "/response_format/type" = "image" }
answer = "crates/ai/tests/fixtures/gemini-figures/drawn.http"
media = { file = "e2e/qa/cassettes/media/cast-captain.png", at = "/steps/1/content/0/data" }
"""
CAST_PICTURES = [
    ("cast-engineer", "the engineer alone", "A reference portrait of one character of a video, the engineer", "cast-engineer"),
    ("cast-engineer-sheet", "the engineer from three sides", "A three-view reference sheet of one character of a video, the engineer", "cast-engineer-sheet"),
    ("cast-mug", "the blue mug alone", "one object of a video, the blue mug: a squat enamel mug", "cast-mug"),
    ("cast-mug-red", "the mug alone, red", "one object of a video, the blue mug: A squat red mug", "cast-mug-red"),
    *((f"cast-{thing}", f"the {thing} alone", f"one object of a video, the {thing}", f"cast-{thing}") for thing in ("headphones", "notebook", "radio")),
    ("cast-scene-both", "a scene with the blue mug and the brass compass", ": the blue mug, a squat enamel mug", "cast-scene-both"),
    ("cast-scene-compass", "a scene with the brass compass", "Brass compass", "cast-scene-compass"),
    ("cast-scene-words", "a scene with the mug from its description", "The recurring objects in this scene look like this:\\nthe blue mug", "cast-scene-words"),
    ("cast-scene-red", "a scene with the red mug", ": the blue mug, A squat red mug", "cast-scene-red"),
    ("cast-scene-blue", "a scene with the blue mug", ": the blue mug, a squat enamel mug", "cast-scene-blue"),
    ("cast-scene-room", "a scene with no object that comes back", " ", "cast-scene-room"),
]

# What Ask Bardo says of the kinds of a scene, with a button that shows where.
HELP = {"kind": "answer", "reply": "On a picked scene, under **What it shows**.", "steps": [
    {"text": "Pick **Found media** and one of the pieces.", "place": "videos/scenes", "anchor": "scene-found"}], "sources": ["scenes#found"], "look": []}
HELPED = """[[cassette]]
id = "scenes-help-found"
call = "Claude text on the quick model, where a scene takes found media"
origin = "written"
capture = false
why_not_captured = "an answer to a question is not the same twice: this one has the step a journey follows"

[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = { "/model" = "claude-haiku-{version}" }
answer = "e2e/qa/cassettes/answers/scenes/scenes-help-found.http"
"""

# The narration of the state `custom-in-cut`, read again: with its words, and
# with one of them changed. The sound is the start of `voice-moon.mp3`.
SATELLITE = ("A satellite as small as a car left for the edge of the map. Its dish was made to whisper across the dark. "
             "For years the whisper was all we had.")
SONDA = " ".join(["Em 1977, uma pequena sonda deixou a Terra numa missão que ninguém esperava que durasse.",
                  "Em um ano, ela já tinha cruzado a órbita de Marte.", "Então o sinal foi sumindo.",
                  "Toda noite, engenheiros tentavam ouvir uma voz vinda do escuro.",
                  "Décadas depois, numa manhã tranquila, as antenas ouviram a sonda de novo."])
VOICES = [("voice-satellite", SATELLITE), ("voice-sonda", SONDA), ("voice-probe-british", " ".join(BRITISH["sentences"]))]
VOICE = """[[cassette]]
id = "{name}"
call = "ElevenLabs narration with its timings, of a state's script"
origin = "written"
capture = false
why_not_captured = "the words of a journey: the call itself is captured as elevenlabs-speech"

[[cassette.step]]
method = "POST"
host = "api.elevenlabs.io"
path = "/v1/text-to-speech/{{voice}}/with-timestamps"
body = {{ "/text" = {{ contains = "{says}" }} }}
answer = "e2e/qa/cassettes/answers/scenes/{name}.http"
media = {{ file = "e2e/qa/cassettes/media/voice-satellite.mp3", at = "/audio_base64" }}
"""

# A picture with references on GPT Image 2.6 Sunburst at the standard quality:
# the adapter's own answer is of Flare at the fine one.
EDITED = ("gpt-image-2.6-flare", "gpt-image-2.6-sunburst"), ('"quality": "high"', '"quality": "medium"')
SUNBURST = """[[cassette]]
id = "scenes-picture-sunburst-references"
call = "OpenAI picture with references on GPT Image 2.6 Sunburst, upright"
origin = "written"
capture = false
why_not_captured = "the words of a journey: the call itself is captured as openai-pictures-references"

[[cassette.step]]
method = "POST"
host = "api.openai.com"
path = "/v1/images/edits"
body = { "/model" = "gpt-image-2.6-sunburst", "/quality" = "medium", "/images" = { present = true } }
answer = "e2e/qa/cassettes/answers/scenes/picture-sunburst-references.http"
media = { file = "e2e/qa/cassettes/media/picture-tall.png", at = "/data/0/b64_json" }
"""

# A project opened again from its folder has no thumbnails kept: the found
# media of its dossier ask for theirs. The banks' own are in `banks.toml`.
FOOTAGE_THUMBNAIL = """[[cassette]]
id = "footage-thumbnail"
call = "The thumbnail of a clip found at Pexels"
origin = "written"
capture = false
why_not_captured = "a file of our own: the bank's file is not kept in the repository"

[[cassette.step]]
method = "GET"
host = "vod-progressive.akamaized.net"
path = "/{file...}.jpg"
answer = "e2e/qa/cassettes/answers/picture.http"
media = { file = "e2e/qa/cassettes/media/picture-wide.jpg" }
"""

# A scene plan asked of the ChatGPT plan, which takes no answer by schema.
CHATGPT_PLAN = """[[cassette]]
id = "scenes-plan-chatgpt-plan"
call = "ChatGPT plan, a scene plan it cannot take"
auth = "plan"
origin = "written"
capture = false
why_not_captured = "a plan: a runner signs in to nobody's plan"

[[cassette.step]]
method = "POST"
host = "api.openai.com"
path = "/v1/responses"
body = { "/model" = "gpt-6{version}", "/text/format/type" = "json_schema" }
answer = "crates/ai/tests/fixtures/chatgpt-plan-text/plan-unsupported-format.http"

[[cassette]]
id = "scenes-chatgpt-plan-models"
call = "ChatGPT plan, the models it has"
auth = "plan"
origin = "written"
capture = false
why_not_captured = "a plan: a runner signs in to nobody's plan"

[[cassette.step]]
method = "GET"
host = "api.openai.com"
path = "/v1/models"
answer = "e2e/qa/cassettes/answers/scenes/chatgpt-plan-models.http"
many = true
"""
PLAN_MODELS = {"models": [{"slug": "gpt-6.2-sol", "visibility": "list"}, {"slug": "gpt-6-luna", "visibility": "list"}]}


# The clips of BytePlus for an upright video: the recordings of `byteplus.toml`
# with another file to download. The final is what ModelArk makes at 1080p,
# 10-bit HEVC; it is `clip-8s-tall.mp4` encoded again with x265.
UPRIGHT = [("byteplus-clip-references", "clip-8s-tall.mp4"), ("byteplus-clip-draft", "clip-8s-tall.mp4"),
           ("byteplus-clip-final", "clip-8s-tall-hevc10.mp4")]


def upright():
    blocks = (HERE.parent / "byteplus.toml").read_text().split("[[cassette]]\n")
    for name, file in UPRIGHT:
        block = next(block for block in blocks if block.startswith(f'id = "{name}"\n'))
        # What stands between two recordings is about the next one.
        block = re.sub(r"\n\n#[^[]*$", "\n", block)
        yield "[[cassette]]\n" + re.sub(r"clip-8s-wide\.mp4", file, block).replace(
            f'id = "{name}"', f'id = "{name}-tall"').replace('call = "BytePlus Seedance ', 'call = "BytePlus Seedance, upright: ').strip() + "\n"


def spoken(text):
    """Each letter of `text` with when it is said, evenly over ten seconds and a half."""
    each = 10.5 / len(text)
    timed = {"characters": list(text), "character_start_times_seconds": [round(at * each, 3) for at in range(len(text))],
             "character_end_times_seconds": [round((at + 1) * each, 3) for at in range(len(text))]}
    said = json.dumps({"audio_base64": "", "alignment": timed, "normalized_alignment": timed}, separators=(",", ":"))
    return f"HTTP/2 200\ncontent-type: application/json; charset=utf-8\ncharacter-cost: {len(text)}\n\n{said}"


def main():
    texts.CALLS.update(CALLS)
    folder = HERE / "scenes"
    folder.mkdir(exist_ok=True)
    for old in folder.glob("*.http"):
        old.unlink()
    out = ["# What the models say in the journeys of Scenes.\n# Written by `answers/scene_texts.py`: change it there.\n"]
    for name, who, call, says, wait in ANSWERS:
        text = json.dumps(says, ensure_ascii=False)
        head = "HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n"
        write = {"claude": texts.claude, "openai": texts.openai, "gemini": texts.gemini}[who]
        # A page is long: in larger pieces, for a smaller file.
        texts.pieces.__defaults__ = (60 if len(text) < 4000 else 400,)
        (folder / f"{name}.http").write_text(head + write(name, text), newline="\n")
        if wait == "lost":
            (folder / f"{name}.http").unlink()
            out.append(f'[[cassette]]\nid = "{name}"\ncall = "{texts.WHO[who]} {call}, out of reach"\norigin = "written"\ncapture = false\n'
                       f'why_not_captured = "a failure: a live call cannot be made to fail this way"\n\n[[cassette.step]]\n{texts.request(who, call)}fails = "not-sent"\n')
            continue
        slowly = ", slowly" if wait else ""
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "{texts.WHO[who]} {call}{slowly}"\norigin = "written"\ncapture = false\n'
                   f'why_not_captured = "the words of a journey: the call itself is captured once for each provider"\n\n[[cassette.step]]\n'
                   f'{texts.request(who, call).replace("claude-opus-", "claude-haiku-" if call == "answer about Bardo" else "claude-opus-")}answer = "e2e/qa/cassettes/answers/scenes/{name}.http"\n' + (f"wait_ms = {wait}\n" if wait else ""))
    out += [PICTURE.format(name=name, how=how, why=why, answer=answer) for name, how, why, answer in PICTURES]
    out += [DRAWN_FOR.format(name=name, what=what, says=says, file=file) for name, what, says, file in CAST_PICTURES] + [FIGURE]
    text = json.dumps(HELP, ensure_ascii=False)
    (folder / "scenes-help-found.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + texts.claude("scenes-help-found", text), newline="\n")
    out.append(HELPED)
    for name, said in VOICES:
        (folder / f"{name}.http").write_text(spoken(said), newline="\n")
        out.append(VOICE.format(name=name, says=said[:38]))
    edited = (HERE.parents[3] / "crates/ai/tests/fixtures/openai/images-edited.http").read_text()
    for was, now in EDITED:
        edited = edited.replace(was, now)
    (folder / "picture-sunburst-references.http").write_text(edited, newline="\n")
    out.append(SUNBURST)
    out.append(FOOTAGE_THUMBNAIL)
    (folder / "chatgpt-plan-models.http").write_text("HTTP/2 200\ncontent-type: application/json\n\n" + json.dumps(PLAN_MODELS), newline="\n")
    out.append(CHATGPT_PLAN)
    out += upright()
    (HERE.parent / "scenes.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
