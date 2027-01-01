#!/usr/bin/env python3
"""Writes the states that are long to write by hand: plans, narrations, custom scenes.

    python3 e2e/qa/states/write.py

Each `state(...)` is one `.sql` here. Change them here, not in their files.
"""

import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROBE = "The probe that never came back"
LAMP = "The lamp that makes your desk a set"
COSMONAUT = "The cosmonaut who was erased"
STATION = "The station that fell on Australia"
MOON = "Why the Moon drifts away"


def text(value):
    return "NULL" if value is None else str(value) if isinstance(value, int) else "'" + str(value).replace("'", "''") + "'"


def state(name, about, *parts):
    (HERE / f"{name}.sql").write_text(f"-- {about}\n-- Written by write.py.\n\n" + "\n\n".join(parts) + "\n", newline="\n")


def words(sentences):
    """The words of `sentences` said one after another: where each stands, in bytes and in milliseconds."""
    whole, at, out = " ".join(sentences), 0, []
    clock = 120
    for sentence in sentences:
        for word in sentence.split():
            start = whole.index(word, at)
            at = start + len(word)
            long = 140 + 45 * len(word)
            out.append([len(whole[:start].encode()), len(whole[:at].encode()), clock, clock + long])
            clock += long + 40
        clock += 300
    return whole, out, clock


def narrated(video, sentences):
    """A script and the narration of it, in the voice of the showcase's own."""
    whole, said, length = words(sentences)
    rows = json.dumps(said, separators=(",", ":"))
    return f"""DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = {text(video)});
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = {text(video)});
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, {text(whole)}, created_at FROM video_project WHERE title = {text(video)}
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, {text(whole)}, 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    {len(whole)}, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), {length}, created_at
FROM video_project WHERE title = {text(video)};
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('{rows}') w WHERE v.title = {text(video)};"""


def planned(video, sentences, scenes):
    """A plan of `scenes`, one a sentence, drawn or not; `picture` is a file of the repository."""
    _, said, length = words(sentences)
    at, starts = 0, []
    for sentence in sentences:
        starts.append(0 if not starts else said[at][2])
        at += len(sentence.split())
    out = [f"""INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-plan', 0, 0, v.created_at
FROM video_project v, scene_plan p JOIN generation g ON g.id = p.generation_id JOIN video_project o ON o.id = p.project_id
WHERE v.title = {text(video)} AND o.title = {text(PROBE)};
INSERT INTO scene_plan (project_id, id, profile_id, narration_id, generation_id, updated_at)
SELECT v.id, new_id(), v.profile_id, n.id, g.id, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id JOIN generation g ON g.project_id = v.id AND g.output = 'state-plan'
WHERE v.title = {text(video)};"""]
    for index, one in enumerate(scenes):
        ends = starts[index + 1] if index + 1 < len(starts) else length
        given = {"plan_id": "p.id", "position": index, "start_ms": starts[index], "end_ms": ends, "text": text(sentences[index]),
                 "generated_prompt": text(one["prompt"]), "prompt": text(one["prompt"]),
                 "motion_prompt": text(one.get("motion", "Slow push in")), "planned_motion_prompt": text(one.get("motion", "Slow push in"))}
        for name, value in one.items():
            if name not in ("prompt", "motion", "picture", "waits", "raw"):
                given[name] = text(value)
        given.update(one.get("raw", {}))
        for file, slot in (("picture", "image"), ("waits", "pending")):
            if one.get(file):
                name = f"scene-{index + 1}{'-new' if slot == 'pending' else ''}.png"
                out.append(drawing(video, f"state-{name}", one["prompt"]))
                given[f"{slot}_file"] = f"keep(v.id, {text(one[file])}, {text(name)})"
                given[f"{slot}_generation_id"] = f"(SELECT id FROM generation WHERE project_id = v.id AND output = 'state-{name}')"
        out.append(f"INSERT INTO scene ({', '.join(given)})\nSELECT {', '.join(map(str, given.values()))}\n"
                   f"FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = {text(video)};")
    return "\n\n".join(out)


def drawing(video, output, prompt):
    """The provenance of a picture."""
    return f"""INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', {text(prompt)}, {text(output)}, 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = {text(video)};"""


TALL, WIDE = "e2e/qa/cassettes/media/picture-tall.png", "e2e/qa/cassettes/media/picture-wide.png"

LAMP_SAYS = [
    "Your desk at eleven at night feels like an office.",
    "Turn the ring of the Orbit Desk Lamp, and the light dims in one move.",
    "It has three light colors.",
    "It runs on USB-C and ships in two days.",
    "Get yours at the link.",
]
CONFIRMED = f"UPDATE ad_brief SET confirmed_at = changed_at, script_kept_at = changed_at WHERE project_id IN (SELECT id FROM video_project WHERE title = {text(LAMP)});"
state("lamp-narrated", "The ad with its brief confirmed, a script and its narration, and no plan.", CONFIRMED, narrated(LAMP, LAMP_SAYS))


def product(number):
    return {"product_image_id": f"(SELECT i.id FROM product_image i WHERE i.product_id = v.product_id AND i.position = {number})"}


state("lamp-planned", "The ad planned: a drawing, the product in use, two product shots and the end card, all to compose but the drawings.",
      CONFIRMED, narrated(LAMP, LAMP_SAYS), planned(LAMP, LAMP_SAYS, [
          {"prompt": "A bare desk at night under a hard white light, wide", "kind": "drawn", "picture": TALL},
          {"prompt": "A hand turning the ring of the lamp, the light falling on an open notebook", "kind": "product_in_use", "picture": TALL},
          {"prompt": "The lamp alone", "kind": "product_shot", "raw": product(0)},
          {"prompt": "The lamp from the side", "kind": "product_shot", "raw": product(1)},
          {"prompt": "The lamp and the call to action", "kind": "end_card", "raw": product(0)},
      ]))

FIGURES = [
    "Voyager left in 1977.",
    "The first probe is 24.9 billion kilometers away and the second 20.8.",
    "Twenty-five people waited.",
    "Carl Sagan said we are made of star stuff.",
    "The signal faded slowly.",
    "Nobody knows why.",
    "The team kept listening.",
    "They still listen today.",
]
state("figures-narrated", "A Short with figures and a quotation in its narration, and no plan.", narrated(STATION, FIGURES),
      f"UPDATE video_project SET video_format = 'short' WHERE title = {text(STATION)};")
state("long-narrated", "The same narration in a long video, and no plan.", narrated(STATION, FIGURES),
      f"UPDATE video_project SET video_format = 'long' WHERE title = {text(STATION)};")
state("moon-narrated", "The loose video with a script and its narration, and no plan.", narrated(MOON, FIGURES))

TEN = [
    "A satellite as small as a car left for the edge of the map.",
    "Its dish was made to whisper across the dark.",
    "For years the whisper was all we had.",
    "A dish in the desert turned to follow it.",
    "A hundred people slept beside the consoles.",
    "Then came the longest night of the year.",
    "Old film shows them waiting.",
    "Nobody wanted to be the first to leave.",
    "Out there the antenna was still turning.",
    "And in the morning the needle moved.",
]
TEN_SCENES = [
    {"prompt": "An astronaut waving beside a small satellite with 1977 painted on its hull, wide"},
    {"prompt": "A gold dish antenna against black space, close"},
    {"prompt": "Lines of a radio wave on dark paper", "kind": "composed",
     "composition": json.dumps({"format": 1, "design": "title", "title": "A whisper", "title_cue": {"at": 4, "word": "whisper"}})},
    {"prompt": "A white dish in a desert at dusk, seen from its left side"},
    {"prompt": "The white dish in the desert from its left side, with a hundred technicians at its foot"},
    {"prompt": "A wall clock at ten past three in a dark corridor"},
    {"prompt": "Archive film of a control room"},
    {"prompt": "An empty chair with a coat on it, a console glowing behind"},
    {"prompt": "A white dish antenna turning in black space"},
    {"prompt": "The needle of a gauge leaving zero, macro"},
]
FOUND = f"""INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'video', 'found', keep(id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'media-state.mp4'), 'Old film of a control room',
    8000000000, 720, 1280, created_at FROM video_project WHERE title = {text(COSMONAUT)};
UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE file = 'media-state.mp4'), found_in_point_ns = 0
WHERE position = 6 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(COSMONAUT)});"""
state("plan-ten", "A plan of ten scenes with no picture yet: the third composed, the seventh found media.",
      narrated(COSMONAUT, TEN), planned(COSMONAUT, TEN, TEN_SCENES), FOUND)

MANY = [f"{'Night' if n % 2 else 'Day'} {n} of the long crossing was told in one line of the log." for n in range(1, 91)]
state("plan-ninety", "A plan of ninety scenes with no picture yet.", narrated(COSMONAUT, MANY), planned(COSMONAUT, MANY, [
    {"prompt": f"Page {n} of a ship's log on a table, with a lamp {'to the left' if n % 2 else 'to the right'}, seen from above"} for n in range(1, 91)]))

state("pictures-eight", "Eight drawn scenes, the second with a new picture waiting.", narrated(COSMONAUT, TEN[:8]), planned(COSMONAUT, TEN[:8], [
    {**one, "kind": "drawn", "composition": None, "picture": TALL, **({"waits": TALL} if at == 1 else {})} for at, one in enumerate(TEN_SCENES[:8])]))
state("wide-drawn", "A long video of ten drawn scenes.", narrated(COSMONAUT, TEN), planned(COSMONAUT, TEN, [
    {**one, "kind": "drawn", "composition": None, "picture": WIDE} for one in TEN_SCENES]),
      f"UPDATE video_project SET video_format = 'long' WHERE title = {text(COSMONAUT)};")


def pictures(*rows):
    """The lamp's pictures, in place of those of the showcase: (number, kind, file, format, width, height, see-through)."""
    product = "(SELECT id FROM product WHERE name = 'Orbit Desk Lamp')"
    puts = []
    for at, kind, file, kept, width, height, through in rows:
        held = f"kind = '{kind}', image = bytes_of('e2e/qa/states/media/{file}'), format = '{kept}', width = {width}, height = {height}, see_through = {through}, cutout = NULL"
        puts.append(f"UPDATE product_image SET {held} WHERE product_id = {product} AND position = {at};" if at < 2 else
                    "INSERT INTO product_image (id, product_id, position, kind, image, format, width, height, confirmed_at, see_through)\n"
                    f"SELECT new_id(), product_id, {at}, '{kind}', bytes_of('e2e/qa/states/media/{file}'), '{kept}', {width}, {height}, confirmed_at, {through} "
                    f"FROM product_image WHERE product_id = {product} AND position = 0;")
    return "\n".join(puts)


state("lamp-pictures", "The lamp cut out, in a photo too small for the frame, and its app on a phone.", pictures(
    (0, "photo", "lamp-cut-out.png", "image/png", 1200, 1600, 1), (1, "photo", "lamp-small.jpg", "image/jpeg", 600, 600, 0),
    (2, "screen", "lamp-phone.png", "image/png", 1080, 2340, 0)))
state("lamp-computer", "The lamp's second picture is its app on a computer.", pictures((1, "screen", "lamp-computer.png", "image/png", 1920, 1080, 0)))


def custom_page(sentence, line, **more):
    """A page of a custom scene: a rule, a ring and `line`, each on a word of `sentence`."""
    said = [word.strip(".,?!").lower() for word in sentence.split()]
    on = [0, 2, len(said) - 1]
    html = f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><style>
body{{margin:0;width:1080px;height:1920px;background:linear-gradient(var(--ground),var(--ground2))}}
svg{{position:absolute;inset:0}}
text{{font-family:Barlow;font-weight:700;font-size:84px;fill:var(--ink)}}
.in{{animation:in .4s both}}
@keyframes in{{from{{opacity:0}}}}
</style></head><body><svg viewBox="0 0 1080 1920" width="1080" height="1920">
<path d="M120 1180H960" stroke="var(--muted)" stroke-width="10" class="in" style="animation-delay:var(--w{on[0]})"/>
<circle cx="540" cy="860" r="220" stroke="var(--accent)" stroke-width="26" fill="none" class="in" style="animation-delay:var(--w{on[1]})"/>
<text x="120" y="480" class="in" style="animation-delay:var(--w{on[2]})">{line}</text>
</svg></body></html>"""
    return {"page": html, "contract": 1, "shape": "9:16", "faces": "poster", "language": "en",
            "slots": {"slots": [{"slot": at, "at": at, "word": said[at]} for at in on]},
            "writer": CLAUDE, "checker": CLAUDE, "corrections": 0, **more}


CLAUDE = {"provider": "claude", "model": "claude-opus-5-6"}
CLIP, FRAME = "e2e/qa/cassettes/media/clip-8s-tall.mp4", "e2e/qa/cassettes/media/picture-tall.png"


def clip(name):
    return {"file": name, "fingerprint": "state", "length_ms": 8000, "browser": "Edge 149"}


def custom(subject, **more):
    return {"format": 1, "subject": subject, "former": "drawn", **more}


def custom_scenes(video, sentences, scenes, files):
    """A plan whose scenes hold what `scenes` says; `files` are kept in the video's folder under their names."""
    kept = "".join(f"\nSELECT keep(id, {text(file)}, {text(name)}) FROM video_project WHERE title = {text(video)};" for name, file in files)
    return planned(video, sentences, [
        {"prompt": one["subject"] or "A dish under the stars", "custom": json.dumps(one) if one["subject"] else None, "picture": None if kind == "custom" else TALL, "kind": kind} for kind, one in scenes]) + "\n" + kept


WRONG = {"page": custom_page(TEN[6], "They waited", corrections=2), "frames": [{"file": f"attempt-{n}.png", "at_ms": 500 + 900 * n} for n in range(3)],
         "faults": [{"source": "checked", "text": "The ring covers the rule while the line is read."}, {"source": "checked", "text": "The line leaves the frame on the right."}]}
HALF = {"subject": "A gauge whose needle falls as the years pass.", "next": "check", "corrections": 0, "answered": 1, "writer": CLAUDE, "checker": CLAUDE,
        "code": {"text": custom_page(TEN[2], "Years of it")["page"]}}
OFF_ITS_WORDS = custom_page(TEN[4], "A hundred people", clip=clip("custom-words.mp4"))
OFF_ITS_WORDS["slots"]["slots"][1]["word"] = "engineers"
state("custom-every", "A plan with a custom scene in each state one can wait in.", narrated(COSMONAUT, TEN), custom_scenes(COSMONAUT, TEN, [
    ("custom", custom("A small craft leaving a large sphere, and the line of its way out.", in_use=custom_page(TEN[0], "To the edge"))),
    ("custom", custom("Two dishes facing each other, and what one says reaching the other late.", proposed=True)),
    ("custom", custom(HALF["subject"], writing={**HALF, "stopped": {"why": "not_answered", "detail": "The key for Claude is not valid (401)."}})),
    ("custom", custom("A dish turning to keep a dot in sight.", writing={**HALF, "subject": "A dish turning to keep a dot in sight.", "sent": "check", "stopped": {"why": "answer_lost"}})),
    ("custom", custom("A hundred dots, and the lamps beside them.", in_use=OFF_ITS_WORDS)),
    ("custom", custom("A night drawn as a bar longer than the others.", in_use=custom_page(TEN[5], "The longest", corrections=1, clip=clip("custom-used.mp4")),
                      waiting=custom_page(TEN[5], "The longest night", corrections=2, note="Make the words bigger.", clip=clip("custom-new.mp4")))),
    ("drawn", custom("A clock with people around it.", attempt=WRONG)),
    ("drawn", custom("A map with the flag of each country that listened.", attempt={"cannot": "A map needs real coastlines, and the flags are not mine to draw."})),
    ("custom", custom("An antenna turning in the dark.", in_use=custom_page(TEN[8], "Still turning", contract=99, clip=clip("custom-newer.mp4")))),
    ("custom", custom("A needle leaving zero and passing 3,000.", in_use=custom_page(TEN[9], "3,000", corrections=2,
                      numbers=[{"number": "3,000", "from": "entry", "id": None}, {"number": "14", "from": "scale"}],
                      findings=[{"kind": "small", "text": "Still turning", "pixels": 28}, {"kind": "no_origin", "number": "3,000"}]))),
], [(f"custom-{name}.mp4", CLIP) for name in ("words", "used", "new", "newer")] + [(f"attempt-{n}.png", FRAME) for n in range(3)]))
state("custom-to-film", "Custom scenes whose clip was made from other colors, or never made.", narrated(COSMONAUT, TEN[:3]), custom_scenes(COSMONAUT, TEN[:3], [
    ("custom", custom("A small craft leaving a large sphere.", in_use=custom_page(TEN[0], "To the edge", clip=clip("custom-used.mp4")))),
    ("custom", custom("Two dishes facing each other.", in_use=custom_page(TEN[1], "A whisper"))),
    ("custom", custom("A gauge whose needle falls.", proposed=True)),
], [("custom-used.mp4", CLIP)]))
state("custom-in-cut", "A plan whose first scene is custom, its clip made from other colors, and the others drawn.", narrated(COSMONAUT, TEN[:3]), custom_scenes(COSMONAUT, TEN[:3], [
    ("custom", custom("A small craft leaving a large sphere.", in_use=custom_page(TEN[0], "To the edge", clip=clip("custom-used.mp4")))),
    ("drawn", custom("")), ("drawn", custom("")),
], [("custom-used.mp4", CLIP)]))


# Styles, models and the help menus over a video's stages.

IN_PROBE = f"plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(PROBE)})"
state("probe-long", "The video with its plan as a long one, its composed scene drawn, so that it renders in 16:9.",
      f"UPDATE video_project SET video_format = 'long' WHERE title = {text(PROBE)};",
      f"UPDATE scene SET kind = 'drawn' WHERE kind = 'composed' AND {IN_PROBE};")
state("accounts-connected", "The showcase's channel signed in to YouTube, Instagram and X, for what the review of an upload says.",
      """INSERT INTO network_connection (account_id, profile_id, status, identity_id, identity_name, scopes, expires_at, connected_at)
SELECT a.id, c.profile_id, 'connected', 'state-' || a.network, 'Space Archives',
    CASE a.network WHEN 'youtube' THEN 'https://www.googleapis.com/auth/youtube' WHEN 'x' THEN 'tweet.read tweet.write users.read media.write offline.access'
        ELSE 'instagram_basic instagram_content_publish instagram_manage_insights pages_show_list pages_read_engagement' END,
    4102444800000, 1767225600000
FROM network_account a JOIN channel c ON c.id = a.channel_id WHERE c.name = 'Space Archives' AND a.network IN ('youtube', 'instagram_reels', 'x');""")
state("probe-credited", "The third scene of the video with its plan shows a found picture, which its posts credit.",
      f"""INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'picture', 'found', keep(id, {text(TALL)}, 'credited-state.png'), 'A dish at night', 0, 720, 1280, created_at
FROM video_project WHERE title = {text(PROBE)};
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions,
    found_at, downloaded_at, size, checksum)
SELECT new_id(), project_id, id, 'openverse', 'state-1', 'https://example.org/page/1', 'cc-by-4.0', 'A dish at night', 'Ana Lima', 'cc-by-4.0', 'cc-by-4.0',
    '“A dish at night” by Ana Lima, CC BY 4.0', 'technological-measures', imported_at, imported_at, 1000, '{"0" * 64}'
FROM media_asset WHERE file = 'credited-state.png';
UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE file = 'credited-state.png')
WHERE position = 2 AND {IN_PROBE};""")
state("lamp-written", "The ad's post texts written, as the showcase's own video has them.",
      f"""INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-metadata', 0, 0, v.created_at
FROM video_project v, (SELECT g.template_version_id FROM video_metadata m JOIN generation g ON g.id = m.generation_id LIMIT 1) g
WHERE v.title = {text(LAMP)};
INSERT INTO video_metadata (project_id, network, profile_id, title, description, tags, generation_id, edited, updated_at)
SELECT v.id, m.network, v.profile_id, 'A desk lit in one move', 'Turn the ring and the light dims. It runs on USB-C.', 'desk', g.id, 0, v.created_at
FROM video_project v JOIN generation g ON g.project_id = v.id AND g.output = 'state-metadata',
    video_metadata m JOIN video_project o ON o.id = m.project_id AND o.title = {text(PROBE)}
WHERE v.title = {text(LAMP)};""")


state("take-ready", "The video's recording is a real file of eight seconds, and its narrator has a look: its take can be made into a performed clip.",
      f"""UPDATE capture SET duration_ms = 8000, video_file = keep(project_id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'capture-state.mp4')
WHERE project_id IN (SELECT id FROM video_project WHERE title = {text(PROBE)});
SELECT keep(project_id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-' || narration_id || '.mp3') FROM capture;
UPDATE capture_take SET end_ms = 8000;
INSERT INTO persona_look (persona_id, slot, image, format, width, height, source, realistic, made_at)
SELECT id, 'current', bytes_of({text(TALL)}), 'png', 720, 1280, 'imported', 1, 1767225600000 FROM persona;""")
state("take-depth", "The video's take in Depth, on a model that takes it, its analysis done.",
      """UPDATE capture_take SET mode = 'depth', take_provider = 'higgsfield', take_model = 'bytedance/seedance-2.5/video-edit';
INSERT INTO take_analysis (project_id, capture_id, position, part, revision, device, model, frames, no_face, several_faces, small_face, turned,
    mask_jumps, depth_far, depth_near, finished_at)
SELECT project_id, capture_id, position, 'depth', revision, 'gpu', 'state', frames, 0, 0, 0, 0, 0, 1000, 60000, finished_at FROM take_analysis WHERE part = 'face';""")
IN_LAMP = f"plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(LAMP)})"
state("lamp-in-use", "After lamp-planned: the product in use drawn with the lamp's photo and animated, and neither looked at yet.",
      f"""UPDATE scene SET product_checks = '1,0,-,-' WHERE position = 1 AND {IN_LAMP};
INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id, generation_id)
SELECT s.plan_id, s.position, 'current', keep(p.project_id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'clip-state.mp4'), 8, s.image_generation_id, s.image_generation_id
FROM scene s JOIN scene_plan p ON p.id = s.plan_id WHERE s.position = 1 AND s.{IN_LAMP};""")
SHIP, AGROUND = "O navio que sumiu duas vezes", ["O navio deixou o porto antes do amanhecer.", "Dois anos depois, outra tripulação o viu no mesmo lugar."]
state("ship-planned", "The video of the other channel narrated and planned in two scenes with no picture yet.",
      narrated(SHIP, AGROUND), planned(SHIP, AGROUND, [
          {"prompt": "A dark steamship leaving a harbour before dawn, seen from the pier"},
          {"prompt": "The same steamship still and silent in fog, seen from a small boat"}]))
state("pace-narrated", "A Short and a long video of one channel with the same narration, and no plan.",
      narrated(COSMONAUT, FIGURES), f"UPDATE video_project SET video_format = 'short' WHERE title = {text(COSMONAUT)};",
      narrated(STATION, FIGURES), f"UPDATE video_project SET video_format = 'long' WHERE title = {text(STATION)};")
