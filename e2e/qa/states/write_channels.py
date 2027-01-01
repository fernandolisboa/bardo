#!/usr/bin/env python3
"""Writes the states of the journeys of Channels, with what `write.py` has.

    python3 e2e/qa/states/write_channels.py
"""

from write import COSMONAUT, HERE, LAMP, STATION, TEN, state, text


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
