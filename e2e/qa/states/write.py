#!/usr/bin/env python3
"""Writes the states that are long to write by hand: plans, narrations, custom scenes.

    python3 e2e/qa/states/write.py

Each `state(...)` is one `.sql` here. Change them here, not in their files.
"""

import hashlib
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
# A loose video has no folder before something is made in it.
LOOSE = "(SELECT replace(folder, 'Archives', 'Global') || '/Loose videos' FROM project WHERE name = 'Archives')"
state("moon-narrated", "The loose video with a folder of its own, a script and its narration, and no plan.",
      f"""UPDATE video_project SET loose_folder = {LOOSE}, folder_name = 'moon-' || substr(id, 1, 8) WHERE title = {text(MOON)};
SELECT keep_in(loose_folder || '/' || folder_name, {text(TALL)}, 'folder.png') FROM video_project WHERE title = {text(MOON)};""",
      narrated(MOON, FIGURES))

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

def footage(name, clip, ns, look, warnings):
    """Found footage approved on the Media tab of the cosmonaut's dossier, with what its review wrote."""
    file = name.lower().replace(" ", "-")
    kept = (HERE.parent / "cassettes/media" / clip).read_bytes()
    return f"""INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'video', 'found', keep(id, 'e2e/qa/cassettes/media/{clip}', 'found-{name}.mp4'), {text(name)},
    {ns}, 720, 1280, created_at FROM video_project WHERE title = {text(COSMONAUT)};
INSERT INTO media_candidate (id, project_id, bank, result_id, kind, page, file, thumbnail, title, author, width, height, seconds,
    licence, stated, raw_licence, term, state, found_at, asset_id, reviewed_at, review_model, summary, look_line, fit, fit_reason, illustrates, warnings)
SELECT new_id(), project_id, 'nasa', {text(name)}, 'footage', 'https://images.nasa.gov/state/{file}', 'https://images-assets.nasa.gov/state/{file}.mp4',
    'https://images-assets.nasa.gov/state/{file}-thumb.jpg', name, 'NASA', 720, 1280, {ns / 1e9}, 'us-gov', 'us-gov', 'us-gov', 'control room',
    'approved', imported_at, id, {look and 'imported_at' or 'NULL'}, {look and "'claude-opus-5-6'" or 'NULL'}, {look and 'name' or 'NULL'}, {look and text(look) or 'NULL'}, 80, 'It shows the room.', '', {text(warnings)}
FROM media_asset WHERE file = 'found-{name}.mp4';
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions,
    found_at, downloaded_at, size, checksum)
SELECT new_id(), project_id, id, 'nasa', {text(name)}, 'https://images.nasa.gov/state/{file}', 'us-gov', name, 'NASA', 'us-gov', 'us-gov',
    {text(f'“{name}”, NASA, https://images.nasa.gov/state/{file}')}, 'no-agency-insignia,no-endorsement,no-astronaut-promotion', imported_at, imported_at, {len(kept)}, '{hashlib.sha256(kept).hexdigest()}'
FROM media_asset WHERE file = 'found-{name}.mp4';"""


def shown(position, name):
    return f"""UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE file = 'found-{name}.mp4'), found_in_point_ns = 0
WHERE position = {position} AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(COSMONAUT)});"""


state("found-media", "On top of eight drawn scenes: three pieces of found footage, the fifth scene showing one and the seventh one with a person in it.",
      f"INSERT INTO dossier (video_project_id, marks, created_at) SELECT id, 'fact', created_at FROM video_project WHERE title = {text(COSMONAUT)};",
      footage("Control room", "clip-8s-tall.mp4", 8000000000, "Grainy black and white film of the sixties, soft edges.", ""),
      footage("Tape reel", "clip-2s-tall.mp4", 1500000000, "Hard colors of a test card.", ""),
      footage("Operator at a desk", "clip-8s-tall.mp4", 8000000000, "Warm home film.", "person"),
      shown(4, "Control room"), shown(6, "Operator at a desk"))


MANY = [f"{'Night' if n % 2 else 'Day'} {n} of the long crossing was told in one line of the log." for n in range(1, 91)]
state("plan-ninety", "A plan of ninety scenes with no picture yet.", narrated(COSMONAUT, MANY), planned(COSMONAUT, MANY, [
    {"prompt": f"Page {n} of a ship's log on a table, with a lamp {'to the left' if n % 2 else 'to the right'}, seen from above"} for n in range(1, 91)]))

state("pictures-eight", "Eight drawn scenes, the second with a new picture waiting.", narrated(COSMONAUT, TEN[:8]), planned(COSMONAUT, TEN[:8], [
    {**one, "kind": "drawn", "composition": None, "picture": TALL, **({"waits": TALL} if at == 1 else {})} for at, one in enumerate(TEN_SCENES[:8])]))
state("wide-drawn", "A long video of ten drawn scenes.", narrated(COSMONAUT, TEN), planned(COSMONAUT, TEN, [
    {**one, "kind": "drawn", "composition": None, "picture": WIDE} for one in TEN_SCENES]),
      f"UPDATE video_project SET video_format = 'long' WHERE title = {text(COSMONAUT)};")
OLDER = f"UPDATE scene_plan SET narration_id = new_id() WHERE project_id IN (SELECT id FROM video_project WHERE title = {text(COSMONAUT)});"
state("plan-out-of-date", "On top of a plan of the cosmonaut: its narration was made again since, with the same words.", OLDER)
state("plan-other-words", "On top of a plan of the cosmonaut: its narration was made again since, with other words.", OLDER,
      f"""UPDATE scene SET text = 'A satellite as big as a house left for the edge of the map.'
WHERE position = 0 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(COSMONAUT)});""")
state("shots-older", "On top of composed product shots: their files as an older version left them, with no layout noted.",
      "UPDATE scene SET shot_look = NULL WHERE shot_file IS NOT NULL;")
state("composed-gone", "On top of composed scenes: the clip of the first is no longer in the project's folder.",
      "UPDATE scene SET composed_file = 'gone-' || composed_file WHERE composed_file IS NOT NULL AND position = 0;")
OF_PROBE = f"SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(PROBE)}"
UNSEEN = f"""INSERT INTO unseen (project_id, kind, thing_id, made_at)
SELECT p.project_id, 'plan', p.generation_id, p.updated_at FROM scene_plan p WHERE p.id IN ({OF_PROBE});
INSERT INTO unseen (project_id, kind, thing_id, made_at)
SELECT p.project_id, 'picture', s.image_generation_id, p.updated_at FROM scene s JOIN scene_plan p ON p.id = s.plan_id
WHERE s.position IN (0, 1, 3) AND s.image_generation_id IS NOT NULL AND p.id IN ({OF_PROBE});"""
state("probe-unseen", "The probe with a plan and three pictures a run ahead made and nobody looked at.", UNSEEN)
state("probe-notices", "The probe with a notice of each kind: its pictures in another style and with an older face, a job that failed and things nobody looked at.", UNSEEN,
      f"UPDATE video_project SET visual_style = 'noir' WHERE title = {text(PROBE)};",
      f"""INSERT INTO scene_cast (plan_id, position, name, generated_description, description, portrait_file, portrait_generation_id)
SELECT p.id, 0, 'The engineer', 'A woman of forty in a white coat.', 'A woman of forty in a white coat.', keep(p.project_id, '{TALL}', 'portrait-state.png'), (SELECT image_generation_id FROM scene WHERE plan_id = p.id AND position = 0)
FROM scene_plan p WHERE p.id IN ({OF_PROBE});
UPDATE scene SET cast_members = '0', image_portraits = '0:-' WHERE position IN (1, 3) AND plan_id IN ({OF_PROBE});
INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts, failure_kind, failure_detail, owner_project_id, project_name, channel_name, video_title)
SELECT new_id(), profile_id, kind, payload, 'failed', 200, 4, 'provider_unavailable', 'The provider did not answer.', owner_project_id, project_name, channel_name, video_title
FROM job WHERE kind = 'scene_images' AND state = 'done' AND video_title = {text(PROBE)} LIMIT 1;""")
state("no-budgets", "No budget of the month on any provider.", "DELETE FROM budget;", "DELETE FROM project_budget;")
state("nothing-posted", "No video was posted yet, so each has a next step.", "DELETE FROM publication;")
state("studio-profile", "A profile of an older version, in a layout that is no more.", "UPDATE user_profile SET ui_style = 'studio', scenes_view = 'table';")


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
state("lamp-on-plain-ground", "The lamp alone on a plain ground, which Bardo can cut out.", pictures((0, "photo", "lamp-on-plain-ground.png", "image/png", 1200, 1600, 0)))
state("lamp-rendered", "The ad with a file for YouTube and its texts for an ad manager.", f"""
INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs,
    loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, a.profile_id, a.id, a.network, '9:16', 1080, 'h264', 8000, 60, -140,
    keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'youtube-state.mp4'), 'libopenh264', 17000000000, 1, 'state', v.created_at
FROM network_account a JOIN video_project v ON v.channel_id = a.channel_id WHERE v.title = '{LAMP}' AND a.network = 'youtube';
INSERT INTO ad_texts (project_id, primary_text, headline, edited)
SELECT id, 'Your desk at eleven at night, and one small planet of light.', 'A small planet for your desk', 0 FROM video_project WHERE title = '{LAMP}';
""")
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


state("custom-to-write", "A plan whose first scene is a custom one nobody wrote yet, and the others drawn.", narrated(COSMONAUT, TEN[:3]), custom_scenes(COSMONAUT, TEN[:3], [
    ("custom", custom("A small craft leaving a large sphere, and the line of its way out.", proposed=True)),
    ("drawn", custom("")), ("drawn", custom(""))], []))
state("draft-clip", "The clip of the probe's second scene is a draft in use, with its final still to make.",
      f"""UPDATE scene_clip SET slot = 'current', draft_handle = 'cgt-draft', draft_model = 'byteplus:seedance-2-5/1080p', draft_final = 'finishes'
WHERE slot = 'pending' AND position = 1 AND plan_id IN ({OF_PROBE});""")
state("claude-plan", "Claude is asked through the plan first.", "UPDATE user_profile SET claude_route = 'claude-plan';")
state("lamp-cutout", "The second photo of the lamp was cut out, and the cutout waits to be chosen.",
      f"""INSERT INTO product_cutout (image_id, picture, doubts, made_at)
SELECT second.id, first.image, '', unixepoch() * 1000 FROM product_image second
JOIN product_image first ON first.product_id = second.product_id AND first.position = 0
WHERE second.position = 1 AND second.product_id IN (SELECT product_id FROM video_project WHERE title = {text(LAMP)});""")
state("long-title", "The ad has a title no narrow window has room for.",
      f"UPDATE video_project SET title = 'The lamp that makes your desk a set, filmed in one take at eleven at night' WHERE title = {text(LAMP)};")
state("lamp-captured", "On top of the planned ad: its narration is a performance the user recorded, with one take in depth mode.",
      f"""UPDATE narration SET source = 'captured', recording_name = 'desk-lamp.mp4', aligner = 'elevenlabs', billed_characters = NULL WHERE project_id IN (SELECT id FROM video_project WHERE title = {text(LAMP)});
INSERT INTO capture (project_id, id, profile_id, file_name, video_file, width, height, fps_milli, duration_ms, confirmation, confirmed_at, voice, narration_id, coverage, imported_at)
SELECT v.id, new_id(), v.profile_id, 'desk-lamp.mp4', keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'capture-state.mp4'), 1080, 1920, 30000, n.duration_ms,
    'This recording is mine.', v.created_at, 'own', n.id, 1000, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id WHERE v.title = {text(LAMP)};
INSERT INTO capture_take (project_id, position, first_word, end_word, start_ms, end_ms, revision, mode)
SELECT v.id, 0, 0, (SELECT COUNT(*) FROM narration_word w WHERE w.narration_id = n.id), 0, n.duration_ms, 1, 'depth'
FROM video_project v JOIN narration n ON n.project_id = v.id WHERE v.title = {text(LAMP)};""")
state("low-cap", "Every video has a cap of ten cents.", "UPDATE video_project SET spend_cap_kind = 'own', spend_cap_micros = 100000;")
state("custom-go-on", "A custom scene whose writing stopped half way, asked to show something else since, and two drawn ones.", narrated(COSMONAUT, TEN[:3]), custom_scenes(COSMONAUT, TEN[:3], [
    ("custom", custom("A satellite the size of a car beside a car.", writing={**HALF, "stopped": {"why": "answer_lost"}})),
    ("drawn", custom("")), ("drawn", custom(""))], []))
def rendered(video, aspect):
    """A file for YouTube; the cut it came from is not known, so it reads out of date."""
    return f"""INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '{aspect}', 1080, 'h264', 8000, 60, -140, keep(v.id, '{CLIP}', 'render-state.mp4'), 'libopenh264', 8000000000, 1000000, 'state', unixepoch() * 1000
FROM video_project v JOIN network_account a ON a.channel_id = v.channel_id AND a.network = 'youtube' WHERE v.title = {text(video)};"""


state("probe-rendered", "The probe has a file for YouTube, so Publish is open.", rendered(PROBE, "9:16"))
state("long-rendered", "On top of a long video of ten drawn scenes: a file of it for YouTube, its posts' texts and three chapters.", rendered(COSMONAUT, "16:9"),
      f"""INSERT INTO video_metadata (project_id, network, profile_id, title, description, tags, generation_id, edited, updated_at)
SELECT v.id, m.network, m.profile_id, 'The cosmonaut nobody would name', 'A radio operator heard a voice that no list of names had.', 'space' || char(10) || 'history', m.generation_id, 0, m.updated_at
FROM video_metadata m JOIN video_project p ON p.id = m.project_id AND p.title = {text(PROBE)} JOIN video_project v ON v.title = {text(COSMONAUT)};
INSERT INTO chapters (project_id, profile_id, include, narration_id, generation_id, edited, updated_at)
SELECT v.id, v.profile_id, 1, (SELECT narration_id FROM scene_plan WHERE project_id = v.id), (SELECT generation_id FROM video_metadata WHERE project_id = v.id LIMIT 1), 0, unixepoch() * 1000
FROM video_project v WHERE v.title = {text(COSMONAUT)};""",
      *[f"INSERT INTO chapter (project_id, position, start_ms, title) SELECT id, {n}, {at}, '{name}' FROM video_project WHERE title = {text(COSMONAUT)};"
        for n, (at, name) in enumerate([(0, "The voice"), (11000, "The list"), (22000, "The photo")])])

PROBE_SAYS = ["In 1977 a small probe left Earth on a mission nobody expected to last."]
NARRADORA = "(SELECT id FROM persona WHERE name LIKE 'Narradora Documental%')"
state("probe-custom", "The first scene of the probe is custom with its clip, the second has camera rows, and the other channel has a narrator.",
      f"""UPDATE scene SET kind = 'custom', custom = {text(json.dumps(custom("A probe leaving the Earth.", in_use=custom_page(PROBE_SAYS[0], "Nobody expected it to last", clip=clip("custom-used.mp4")))))}
WHERE position = 0 AND plan_id IN ({OF_PROBE});
SELECT keep(id, '{CLIP}', 'custom-used.mp4') FROM video_project WHERE title = {text(PROBE)};
UPDATE scene SET camera_position = 'Low, from the ground', camera_lens = 'Long lens', camera_move = 'Slow push in', camera_learns = 'How far the probe has gone'
WHERE position = 1 AND plan_id IN ({OF_PROBE});
UPDATE channel SET default_persona_id = {NARRADORA} WHERE name = 'Vozes do Mar';""")
state("channel-british", "The other channel speaks English, to the United Kingdom.", "UPDATE channel SET language = 'en', country = 'GB' WHERE name = 'Vozes do Mar';")

state("moon-composed", "The loose video planned, with two composed scenes.", narrated(MOON, TEN[:3]), planned(MOON, TEN[:3], [
    {"prompt": "A card with a title", "kind": "composed",
     "composition": json.dumps({"format": 1, "design": "title", "title": "To the edge", "title_cue": {"at": 0, "word": "a"}})},
    {"prompt": "A dish antenna at dusk", "kind": "drawn", "picture": TALL},
    {"prompt": "A card with a title", "kind": "composed",
     "composition": json.dumps({"format": 1, "design": "title", "title": "A whisper", "title_cue": {"at": 0, "word": "for"}})},
]))
state("pictures-seven", "Eight drawn scenes, the first with no picture.", narrated(COSMONAUT, TEN[:8]), planned(COSMONAUT, TEN[:8], [
    {**one, "kind": "drawn", "composition": None, **({"picture": TALL} if at else {})} for at, one in enumerate(TEN_SCENES[:8])]))
state("pictures-eight-less-one", "Eight drawn scenes, the second with a new picture waiting and the last with no picture, so that a first reading of the plan is still offered.", narrated(COSMONAUT, TEN[:8]), planned(COSMONAUT, TEN[:8], [
    {**one, "kind": "drawn", "composition": None, **({"picture": TALL} if at < 7 else {}), **({"waits": TALL} if at == 1 else {})} for at, one in enumerate(TEN_SCENES[:8])]))
state("narrator-silent", "The voice of every narrator is no longer at its provider, so none of them reads a script.", "UPDATE persona SET voice_flag = 'unavailable';")
state("ten-engineer", "The same woman comes back in the first two of the ten scenes, drawn from the words alone.", f"""INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only)
SELECT p.id, 0, 'the engineer', 'a woman of about fifty with grey hair in a bun', 'a woman of about fifty with grey hair in a bun', 'person', 1 FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(COSMONAUT)};
UPDATE scene SET cast_members = '0' WHERE position IN (0, 1) AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(COSMONAUT)});""")
state("probe-priced", "The probe's first scene shows someone with a portrait and is animated by a model that takes a motion guide: every button of a scene that spends is there.",
      drawing(PROBE, "state-portrait.png", "the engineer"),
      f"""INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, 0, 'the engineer', 'a woman of about fifty with grey hair in a bun', 'a woman of about fifty with grey hair in a bun', 'person', 0, keep(v.id, 'e2e/qa/cassettes/media/picture-tall.png', 'state-portrait.png'), (SELECT id FROM generation WHERE output = 'state-portrait.png')
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(PROBE)};
UPDATE scene SET cast_members = '0', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait.png'), clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p'
WHERE position = 0 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(PROBE)});""")
state("custom-dossier", "The video of the custom scenes has a dossier with one confirmed fact, and no entry says 3,000.",
      f"INSERT INTO dossier (video_project_id, marks, created_at) SELECT id, 'fact', created_at FROM video_project WHERE title = {text(COSMONAUT)};",
      f"""INSERT INTO dossier_entry (id, video_project_id, position, mark, kind, text, arrived, origin, state, added_at, changed_at)
SELECT new_id(), id, 0, 'fact', 'point', 'The satellite left in 1977.', 'The satellite left in 1977.', 'typed', 'confirmed', created_at, created_at FROM video_project WHERE title = {text(COSMONAUT)};""")
state("probe-free", "The narrators, the products and the learned style belong to no project, so the channel of the probe can move to another one.",
      "UPDATE persona SET owner_project_id = NULL;\nUPDATE product SET owner_project_id = NULL;\nUPDATE learned_style SET owner_project_id = NULL;")


def unsafe(sentence, line, put):
    """A page that holds what a page may not."""
    made = custom_page(sentence, line)
    return {**made, "page": made["page"].replace("</body>", put + "</body>")}


state("custom-unsafe", "Three custom scenes to film whose pages hold a script, a link and a picture from an address.", narrated(COSMONAUT, TEN[:3]), custom_scenes(COSMONAUT, TEN[:3], [
    ("custom", custom("A page with a script.", in_use=unsafe(TEN[0], "To the edge", "<script>document.title = 1</script>"))),
    ("custom", custom("A page with a link.", in_use=unsafe(TEN[1], "A whisper", '<a href="https://example.com/">more</a>'))),
    ("custom", custom("A page with a picture from an address.", in_use=unsafe(TEN[2], "Years of it", '<img src="https://example.com/a.png">'))),
], []))


# --- Characters, objects, sheets and motion guides (#1048) ---

CAST = "e2e/qa/cassettes/media/cast-"
# The World folder of the showcase's space project, where its items' pictures are.
WORLD = "(SELECT folder || '/World' FROM project WHERE name = 'Archives')"


def pictured(item, file, name, look="ink"):
    """A kept picture of an item of the World; `look` is a style's code, or `notes` for the look of the space channel's own notes."""
    channel, notes = ("look_channel", "look_notes") if look == "notes" else ("NULL", "NULL")
    return f"""INSERT INTO reference_picture (id, character_id, look, look_channel, look_notes, file, provider, model, prompt, origin, generated_at, kept)
SELECT new_id(), c.id, {text(look)}, r.{channel}, r.{notes}, keep_in({WORLD}, {text(CAST + file)}, {text(name)}), r.provider, r.model, c.appearance, r.origin, r.generated_at, 1
FROM character c, reference_picture r JOIN character v ON v.id = r.character_id
WHERE c.name = {text(item)} AND v.name = 'Captain Vega' AND r.look = 'notes';""".replace("r.NULL", "NULL")


def of_video(video):
    return f"(SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(video)})"


def comes_back(video, position, name, look, file=None, kind="person", alone=0):
    """Someone or something that comes back in the plan of `video`, with a picture when `file` is given; `alone`, drawn from the words alone."""
    portrait = f"state-portrait-{position}.png"
    made = f"(SELECT id FROM generation WHERE output = {text(portrait)})"
    return (drawing(video, portrait, name) + "\n" if file else "") + f"""INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only, portrait_file, portrait_generation_id)
SELECT p.id, {position}, {text(name)}, {text(look)}, {text(look)}, {text(kind)}, {alone}, {f"keep(v.id, {text(CAST + file)}, {text(portrait)})" if file else "NULL"}, {made if file else "NULL"}
FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(video)};"""


ENGINEER = "a woman of about fifty with grey hair in a bun, round glasses, a thin face, a beige cardigan over a white blouse"
state("world-pictures", "The compass and the bridge of the space project have a picture in the look of its channel.",
      pictured("Brass compass", "compass.png", "character-state-compass.png", "notes"), pictured("The bridge", "bridge.png", "character-state-bridge.png", "notes"))
# What a plan kept before objects came back in it: people, and nothing of an object.
state("plan-before-objects", "The probe's plan as it was kept before recurring objects: one face, drawn, and no object anywhere.",
      comes_back(PROBE, 0, "the engineer", ENGINEER, "engineer.png"),
      f"UPDATE scene SET cast_members = '0', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait-0.png') WHERE position >= 2 AND plan_id = {of_video(PROBE)};")
state("plan-with-cast", "The probe's fourth scene shows three people (with a portrait, from the words alone, not drawn yet) and a mug with its picture; its second, the first of them and the mug.",
      comes_back(PROBE, 0, "the engineer", ENGINEER, "engineer.png"),
      comes_back(PROBE, 1, "the night guard", "a tall man of about sixty with a grey moustache and a dark blue uniform", alone=1),
      comes_back(PROBE, 2, "the student", "a young man with curly hair and a yellow jumper"),
      comes_back(PROBE, 3, "the blue mug", "a squat enamel mug, 9 cm tall, cobalt blue with a white rim and a chip on the handle", "mug.png", "object"),
      f"""UPDATE scene SET cast_members = '0,1,2,3', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait-0.png') || ',1:-,2:-,3:'
    || (SELECT id FROM generation WHERE output = 'state-portrait-3.png') WHERE position = 3 AND plan_id = {of_video(PROBE)};
UPDATE scene SET cast_members = '0,3', image_portraits = '0:' || (SELECT id FROM generation WHERE output = 'state-portrait-0.png') || ',3:'
    || (SELECT id FROM generation WHERE output = 'state-portrait-3.png') WHERE position = 1 AND plan_id = {of_video(PROBE)};""")
GUIDED = "'higgsfield-plan', clip_model = 'seedance_2_0/1080p'"
state("guide-model", "The probe's first and fourth scenes are animated by a model that takes a motion guide.",
      f"UPDATE scene SET clip_provider = {GUIDED} WHERE position IN (0, 3) AND plan_id = {of_video(PROBE)};")


def guided(video, position, approved, clip=None):
    """The drawn guide of two shots on a scene, and the clip made with it: `draft`, `final` or none."""
    file, made = f"state-guide-{position}.mp4", f"state-clip-{position}.mp4"
    here = f"position = {position} AND plan_id = {of_video(video)}"
    out = [f"""UPDATE scene SET clip_provider = {GUIDED}, motion_guide = json_object(
    'guide', trim(text_of('e2e/qa/states/media/guide.json'), char(10)), 'renderer', 'rust', 'device', 'cpu',
    'file', (SELECT keep(id, 'e2e/qa/states/media/guide.mp4', {text(file)}) FROM video_project WHERE title = {text(video)}),
    'sheet', (SELECT keep(id, 'e2e/qa/states/media/guide-sheet.png', {text(file.replace(".mp4", "-sheet.png"))}) FROM video_project WHERE title = {text(video)}),
    'shape', '9:16', 'length_ms', end_ms - start_ms, 'approved', json({text("true" if approved else "false")})) WHERE {here};
DELETE FROM scene_clip WHERE {here};"""]
    if clip:
        draft = "'state-draft', 'higgsfield-plan:seedance_2_0/1080p', 'upscale'" if clip == "draft" else "NULL, NULL, NULL"
        out.append(drawing(video, made, "The probe rises").replace("'gemini', 'gemini-nano-banana-3'", "'higgsfield-plan', 'seedance_2_0/" + ("480p'" if clip == "draft" else "1080p'")))
        out.append(f"""INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id, generation_id, draft_handle, draft_model, draft_final)
SELECT s.plan_id, s.position, 'current', keep(v.id, {text(CLIP)}, {text(made)}), 8, s.image_generation_id,
    (SELECT id FROM generation WHERE output = {text(made)}), {draft}
FROM scene s JOIN scene_plan p ON p.id = s.plan_id JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(video)} AND s.position = {position};""")
    return "\n".join(out)


state("guide-shots", "Guides of two shots on the probe's scenes: waiting on the first, approved with a final clip on the second and with a draft on the fourth.",
      guided(PROBE, 0, False), guided(PROBE, 1, True, "final"), guided(PROBE, 3, True, "draft"))
state("guide-wide", "The cosmonaut's first scene, in a long video, is animated by a model that takes a motion guide (put `wide-drawn` before).",
      f"UPDATE scene SET clip_provider = {GUIDED} WHERE position = 0 AND plan_id = {of_video(COSMONAUT)};")
state("captain-in-ink", "The probe is drawn in ink, as the captain's pose sheet is, with three poses in use; the bridge has a picture in ink too.",
      f"""UPDATE video_project SET visual_style = 'ink' WHERE title = {text(PROBE)};
UPDATE pose_sheet_picture SET state = 'kept' WHERE pose = 'point';""", pictured("The bridge", "bridge.png", "character-state-bridge-ink.png"))


def told_of_her(name, about, poses=3, style="'ink'", picked=True, proposed=1):
    """What decides whether a plan is told of the captain: her poses in use, the video's style, Who appears and the channel's choice."""
    state(name, about, f"""UPDATE pose_sheet_picture SET state = CASE WHEN pose = 'rest' OR {poses} > 1 THEN 'kept' ELSE 'waiting' END;
UPDATE video_project SET visual_style = {style} WHERE title = {text(PROBE)};
DELETE FROM video_cast_pick WHERE character_id IN (SELECT id FROM character WHERE kind = 'character') AND project_id IN (SELECT id FROM video_project WHERE title = {text(PROBE)});""",
          f"""INSERT INTO video_cast_pick (project_id, character_id, position, instruction)
SELECT v.id, c.id, (SELECT coalesce(max(position), -1) + 1 FROM video_cast_pick WHERE project_id = v.id), ''
FROM video_project v, character c WHERE v.title = {text(PROBE)} AND c.name = 'Captain Vega';""" if picked else "",
          f"UPDATE channel SET propose_composed = {proposed} WHERE id IN (SELECT channel_id FROM video_project WHERE title = {text(PROBE)});")


told_of_her("captain-one-pose", "The captain has one pose in use.", poses=1)
told_of_her("captain-other-style", "The probe is in the channel's own look, and the captain's pose sheet in ink.", style="NULL")
told_of_her("captain-not-picked", "Nobody is picked in Who appears of the probe.", picked=False)
told_of_her("captain-not-proposed", "The channel does not propose composed scenes.", proposed=0)
state("no-characters", "No character in the World of any project nor in the global library.",
      "DELETE FROM video_cast_pick WHERE character_id IN (SELECT id FROM character WHERE kind = 'character');\nDELETE FROM character WHERE kind = 'character';")
state("captain-in-ad", "The captain is picked for the lamp's ad, which is drawn in ink.",
      f"""UPDATE video_project SET visual_style = 'ink' WHERE title = {text(LAMP)};
INSERT INTO video_cast_pick (project_id, character_id, position, instruction)
SELECT v.id, c.id, 0, '' FROM video_project v, character c WHERE v.title = {text(LAMP)} AND c.name = 'Captain Vega';""")
state("moon-planned", "The loose video planned, with a picture for each scene (put `moon-narrated` before).", planned(MOON, FIGURES, [
    {"prompt": one, "picture": TALL} for one in ("The Moon low over the sea", "A dish turned to the sky", "People in a dark room", "A man at a desk of papers", "A needle falling to zero", "An empty chair by a window")[:len(FIGURES)]]))
# Ten sentences of five seconds each.
HER_STORY = [
    "I was on the bridge the night the small probe left the Earth for good.",
    "We gave it four years to live and a camera the size of a shoe.",
    "Nobody in the control room thought that it would still be talking to us.",
    "It passed Mars in a year and sent one grey picture of its shadow.",
    "Then came the long dark between the planets, with nothing at all to see.",
    "We listened every night with our headphones on and the lights turned down low.",
    "In the winter the signal went quiet and half of us went home early.",
    "I stayed with a cold cup of tea and a green line gone flat.",
    "One morning, with no warning, the needle moved and the old printer woke up.",
    "It said only that it was still there, and that was enough for me.",
]
state("captain-tells", "The cosmonaut in ink, told in ten sentences of five seconds, with the captain picked and no plan (put `captain-in-ink` with it).",
      narrated(COSMONAUT, HER_STORY), f"""UPDATE video_project SET visual_style = 'ink' WHERE title = {text(COSMONAUT)};
INSERT INTO video_cast_pick (project_id, character_id, position, instruction)
SELECT v.id, c.id, 0, '' FROM video_project v, character c WHERE v.title = {text(COSMONAUT)} AND c.name = 'Captain Vega';""")
POSE = "pose_sheet_picture p JOIN character c ON c.id = p.character_id JOIN project o ON o.id = c.owner_project_id WHERE c.name = 'Captain Vega' AND p.file IS NOT NULL"
state("captain-file-away", "The files of the captain's poses were taken out of the World folder by hand.",
      f"SELECT COUNT(rename_in(o.folder || '/World', p.file, '../away-' || p.file)) FROM {POSE};")
state("captain-file-back", "The files of the captain's poses are in the World folder again.",
      f"SELECT COUNT(rename_in(o.folder || '/World', '../away-' || p.file, p.file)) FROM {POSE};")
state("no-found-media", "Nothing was found in the banks: no thumbnail of theirs is asked for again in a Bardo that never had it.",
      "DELETE FROM media_candidate;")
state("tours-quiet", "New tours are not pointed out: the help button is its icon and is called Help, whatever the room it has.",
      "UPDATE user_profile SET offer_screen_tours = 0;")
