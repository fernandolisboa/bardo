#!/usr/bin/env python3
"""Writes the states of the journeys of Channels, with what `write.py` has.

    python3 e2e/qa/states/write_channels.py
"""

import json

from write import COSMONAUT, HERE, LAMP, PROBE, STATION, TEN, narrated, planned, state, text


def copies(table, name, *names, more=""):
    """Rows beside the one called `name`, alike in all but the name."""
    return "\n".join([f"CREATE TEMP TABLE copied AS SELECT * FROM {table} WHERE name = {text(name)};"] + [
        f"UPDATE copied SET id = new_id(), name = {text(one)}{more};\nINSERT INTO {table} SELECT * FROM copied;" for one in names] + ["DROP TABLE copied;"])


state("lamp-loose", "The lamp's ad and the angle it came from, as a loose ad's: a loose audience, no channel.",
      f"""INSERT INTO loose_audience (id, profile_id, product_id, name, who, language, country, created_at)
SELECT new_id(), profile_id, id, 'Desk filmers', 'Students who film their desk', 'en', 'US', (SELECT MIN(suggested_at) FROM ad_angle) FROM product WHERE name = 'Orbit Desk Lamp';
UPDATE ad_angle SET channel_id = NULL, theme_id = NULL, audience_id = (SELECT id FROM loose_audience WHERE name = 'Desk filmers') WHERE title = {text(LAMP)};
UPDATE video_project SET channel_id = NULL, theme_id = NULL WHERE title = {text(LAMP)};""")


def script(video, whole):
    """A script nobody narrated yet."""
    return f"""INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, {text(whole)}, created_at FROM video_project WHERE title = {text(video)}
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;"""


state("script-read", "A script of three sentences and one of some minutes, neither narrated.",
      script(COSMONAUT, " ".join(TEN[:3])), script(STATION, (HERE.parent / "cassettes/answers/neptune.txt").read_text().strip()))
OWNED = ", owner_project_id = (SELECT id FROM project WHERE name = 'Archives')"
state("lists-longer", "World, Narrators and Products with four items each, where the showcase has one.",
      copies("character", "Captain Vega", "Doctor Ames", "Radio operator", "The cartographer"),
      copies("persona", "Archivist", "Night watch", "Old sailor", "Young engineer", more=OWNED),
      copies("product", "Orbit Desk Lamp", "Field notebook", "Pocket radio", "Star chart", more=OWNED))
state("channels-many", "Fourteen more channels in the project, more than a window shows; the one used last stays the showcase's.",
      copies("channel", "Space Archives", *[f"Signal room {n:02}" for n in range(1, 15)], more=", updated_at = created_at"))


def alike(*titles, of=PROBE, channel=None, rendered=True, archived=False, posted=False, pictured=True):
    """Videos that repeat all Bardo compares of the one called `of`, each made a day before the last. What is compared is the whole of them: their scenes keep the names of `of`'s files, and none is opened."""
    made = []
    for back, title in enumerate(titles, 1):
        new = f"(SELECT id FROM video_project WHERE title = {text(title)})"
        made += [f"""CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = {text(of)};
UPDATE one SET id = new_id(), title = {text(title)}, theme_id = NULL, created_at = created_at - {back} * 86400000, opened_at = NULL, folder_name = {text(title)}{f", channel_id = (SELECT id FROM channel WHERE name = {text(channel)})" if channel else ""}{", archived_at = unixepoch() * 1000" if archived else ""};
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;""",
                 f"""CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = {text(of)};
UPDATE one SET id = new_id(), project_id = {new}, job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT {new}, s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = {text(of)};
DROP TABLE one;""",
                 f"""CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = {text(of)};
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = {new};
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;""",
                 f"INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT {new}, m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = {text(of)};"]
        if pictured:
            made.append(thumbnail(title))
        if rendered:
            made.append(render(title))
        if posted:
            made.append(f"INSERT INTO publication (id, project_id, network, profile_id, kind, url, posted_at, linked_at) SELECT new_id(), id, 'youtube', profile_id, 'manual', 'https://www.youtube.com/watch?v=alikePosted', created_at, created_at FROM video_project WHERE title = {text(title)};")
    return "\n\n".join(made)


def thumbnail(title):
    return f"""INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = {text(title)};"""


def render(title):
    return f"""INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = {text(title)};"""


PROBES = ["The probe that lost its way", "The probe that heard a storm", "The probe that crossed the rings", "The probe that went dark", "The probe that left the map"]
SHIPS = ["O navio que voltou sozinho", "O navio que ninguém viu", "O navio que mudou de nome", "O navio que virou ilha", "O navio que cantava", "O navio que perdeu o mar"]
state("probe-alike", "Five videos made before the probe that repeat all nine things Bardo compares.",
      thumbnail(PROBE), alike(*PROBES))
state("ships-alike", "Six videos of the second channel, alike in all nine; the last is in progress.",
      alike(*SHIPS[1:], channel="Vozes do Mar"), alike(SHIPS[0], channel="Vozes do Mar", rendered=False))


def titles(sentences):
    """A composed scene a sentence, each saying its last word."""
    return [{"prompt": "A card with a title", "kind": "composed", "composition": json.dumps({
        "format": 1, "design": "title", "title": one.split()[-1].strip(".").capitalize(),
        "title_cue": {"at": len(one.split()) - 1, "word": one.split()[-1].strip(".")}})} for one in sentences]


state("channel-composed", "Beside the probe, two videos of its channel with composed scenes and no clip of them yet: ten in the cosmonaut's, in progress, and three in the station's, put away.",
      narrated(COSMONAUT, TEN), planned(COSMONAUT, TEN, titles(TEN)), narrated(STATION, TEN[:3]), planned(STATION, TEN[:3], titles(TEN[:3])))
