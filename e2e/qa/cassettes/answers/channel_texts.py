#!/usr/bin/env python3
"""Writes what the models say in the journeys of Channels: `channels/*.http` and `../channels.toml`.

    python3 e2e/qa/cassettes/answers/channel_texts.py

As `texts.py`, whose writers it uses: the research of a dossier about "The
station that fell on Australia", its plan, its entries and their check.
"""

import json
from pathlib import Path

import texts

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]

CALLS = {
    "plan of a dossier": ("You plan the next steps of a research", "media_terms"),
    "entries of a dossier": ("You write the entries of a video's dossier", "entries"),
    "check of a dossier's entries": ("You check the entries of a video's dossier", "held"),
}

FALL = "https://skylab.example/last-orbit"
TOWN = "https://esperance.example/the-night-it-fell"
FINE = "https://shire.example/the-littering-fine"
FORUM = "https://forum.example/t/skylab-pieces/1979"

# The captured research, with this topic's pages and notes in place of its own.
RESEARCH = [
    ("I'll read the product", "I'll read the agency's"),
    ('https://lumen"', 'https://skylab.ex"'),
    ('arc.example/\\"', 'ample/last-orbit\\"'),
    ("Lumen Arc desk lamp review", "Skylab pieces Esperance 1979"),
    ("https://lumenarc.example/", FALL),
    ("https://deskreview.example/best-desk-lamps-2026", TOWN),
    ("https://homeoffice.example/lighting/monitor-bars-vs-lamps", FINE),
    ("https://forum.example/t/lumen-arc-worth-it/9912", FORUM),
    ("Lumen Arc desk lamp", "The last orbit of Skylab"),
    ("Best desk lamps of 2026, tested", "The night it fell on Esperance"),
    ("Monitor light bars vs desk lamps", "The littering fine"),
    ("Lumen Arc: worth it?", "Who still has a piece?"),
    ("## Product\\n\\nThe Lumen Arc is a desk lamp with a wide, even light. Its page (", "## The fall\\n\\nSkylab was the first American space station. The agency's page ("),
    (") says it lights a desk up to 160 cm wide, is flicker-free, ", ") says it weighed 77 tonnes, came down on July 11, 1979, and "),
    ("is set by touch and has a 5-year warranty. It sells for US$ 89.\\n\\n## Market\\n\\n", "was turned so that its pieces would fall in the ocean.\\n\\n## The town\\n\\n"),
    ("A 2026 test of desk lamps rated it the best pick for long work days (", "People in Esperance, Western Australia, heard it pass and found pieces the next morning ("),
    ("A light bar sits on the monitor and lights the keyboard, leaving the rest of the desk dim...", "The shire handed the agency a fine of 400 dollars for littering..."),
    ("The usual alternative is a monitor light bar, which lights the keyboard and not the desk.", "The shire fined the agency 400 dollars for littering."),
]


def entry(kind, name, when, text, *sources):
    return {"mark": "fact", "kind": kind, "name": name, "when": when, "text": text, "sources": list(sources)}


ANSWERS = [
    ("dossier-plan", "plan of a dossier", {
        "questions": ["Who paid the littering fine, and when?", "Where are the largest pieces kept today?"],
        "media_terms": [{"term": "Skylab", "shows": "The station in orbit over the Earth."},
                        {"term": "Esperance Western Australia", "shows": "The coast where the pieces fell."}],
    }),
    ("dossier-entries", "entries of a dossier", {"entries": [
        entry("event", "Skylab falls", "July 11, 1979", "Skylab, the first American space station, came down on July 11, 1979.", FALL),
        entry("thing", "Skylab", "", "The station weighed 97 tonnes.", FALL),
        entry("place", "Esperance", "", "People in Esperance, Western Australia, heard it pass and found pieces the next morning.", TOWN),
        entry("point", "", "", "The shire fined the agency 400 dollars for littering.", FINE),
    ]}),
    ("dossier-entries-check", "check of a dossier's entries", {
        "findings": [{"entry": 2, "other": 0, "kind": "detail_differs", "weight": "serious",
                      "what": "The entry says “97 tonnes”, and the notes say “77 tonnes”.",
                      "why": "The size of what fell is what the video is about.",
                      "mend": "Write the weight the agency's page gives."}],
        "held": [1, 3, 4],
    }),
]


def main():
    texts.CALLS.update(CALLS)
    folder = HERE / "channels"
    folder.mkdir(exist_ok=True)
    for old in folder.glob("*.http"):
        old.unlink()
    out = ["# What the models say in the journeys of Channels.\n# Written by `answers/channel_texts.py`: change it there.\n"]
    said = (ROOT / "crates/ai/tests/fixtures/claude/research-whole.http").read_text()
    for was, now in RESEARCH:
        assert was in said, was
        said = said.replace(was, now)
    (folder / "dossier-research.http").write_text(said, newline="\n")
    out.append("""[[cassette]]
id = "dossier-research"
call = "Claude research of a dossier"
origin = "written"
capture = false
why_not_captured = "the words of a journey: the call itself is captured as claude-research"

[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = { "/model" = "claude-opus-{version}", "/tools" = { contains = "web_search" } }
answer = "e2e/qa/cassettes/answers/channels/dossier-research.http"
""")
    for name, call, says in ANSWERS:
        head = "HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n"
        (folder / f"{name}.http").write_text(head + texts.claude(name, json.dumps(says, ensure_ascii=False)), newline="\n")
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "{texts.WHO["claude"]} {call}"\norigin = "written"\ncapture = false\n'
                   f'why_not_captured = "the words of a journey: the call itself is captured once for each provider"\n\n[[cassette.step]]\n'
                   f'{texts.request("claude", call)}answer = "e2e/qa/cassettes/answers/channels/{name}.http"\n')
    (HERE.parent / "channels.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
