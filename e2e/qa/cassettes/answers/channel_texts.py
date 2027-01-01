#!/usr/bin/env python3
"""Writes what the models say in the journeys of Channels: `channels/*.http` and `../channels.toml`.

    python3 e2e/qa/cassettes/answers/channel_texts.py

As `texts.py`, whose writers it uses: the research of a dossier about "The
station that fell on Australia", its plan, its entries and their check, and a
short narration timed, heard and voiced. `media/capture-satellite.mp4` is
`media/voice-satellite.mp3` under a test pattern.
"""

import json
from pathlib import Path

import scene_texts
import texts

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]

CALLS = {
    "plan of a dossier": ("You plan the next steps of a research", "media_terms"),
    "entries of a dossier": ("You write the entries of a video's dossier", "entries"),
    "scene plan with a custom scene": ("You plan the visuals of a faceless YouTube video", "scenes/items/properties/custom"),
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
    # "The probe that never came back": five sentences, the third explained by a drawing made for it.
    ("channel-plan-custom", "scene plan with a custom scene", {
        "story": "A probe leaves Earth, falls silent, and is heard again.",
        "cast": [], "places": [], "props": [],
        "scenes": [scene_texts.scene(at, prompt, custom=shows) for at, (prompt, shows) in enumerate([
            ("A small probe on a launch pad at night, wide", None),
            ("The probe passing Mars, a thin line behind it", None),
            ("A faint wave on a round green screen", {"subject": "A wave runs from a small probe to a dish. As the probe moves away the wave grows flatter, until it is a line."}),
            ("A dish turning under the stars", None),
            ("An antenna field at sunrise", None)])],
    }),
]

# Two clips out at Kling for as long as it takes to open another place and change something there.
SLOW_CLIP = """[[cassette]]
id = "kling-clip-long"
call = "Kling clip from its first frame, long in the making"
origin = "written"
capture = false
why_not_captured = "the call itself is captured as kling-clip"
"""
KLING = "crates/ai/tests/fixtures/kling"
WAITING = """
[[cassette.step]]
method = "GET"
host = "api-singapore.klingai.com"
path = "/tasks"
query = { task_ids = { present = true } }
answer = "%s/status-%s.http"
"""


def slow_clip():
    out = SLOW_CLIP + f"""
[[cassette.step]]
method = "POST"
host = "api-singapore.klingai.com"
path = "/image-to-video/kling-{{version}}"
answer = "{KLING}/submit-submitted.http"
"""
    for state in ["submitted"] + ["processing"] * 5 + ["succeeded"]:
        out += WAITING % (KLING, state)
    return out + f"""
[[cassette.step]]
method = "GET"
host = "cdn.kling.example"
path = "/output/893605946402811985.mp4"
answer = "{KLING}/download-clip.http"
media = {{ file = "e2e/qa/cassettes/media/clip-8s-wide.mp4" }}
"""


# The script of the state `script-read`, as it is spoken in `voice-satellite.mp3`, in `capture-satellite.mp4` and by a
# voice change of it: timed against the script, and written down from the sound with a word that is another.
SAID = [
    ("satellite-aligned", "forced alignment of three sentences", "/v1/forced-alignment", '"/text" = { contains = "A satellite as small" }', None),
    ("satellite-heard", "transcription of three sentences, word for word", "/v1/speech-to-text", '"/model_id" = "scribe_{version}"', None),
    ("satellite-heard-other", "transcription of three sentences, one word another", "/v1/speech-to-text", '"/model_id" = "scribe_{version}"', None),
    ("satellite-voice", "voice change of three sentences", "/v1/voice-changer/{voice}", None, "voice-satellite.mp3"),
]


# What the two free indexes a research looks into have of the station: nothing.
INDEXES = [("station-papers", "papers", "research/papers", {"success": True, "partial": False, "results": []}),
           ("station-government", "US government publications", "gov", {"success": True, "data": {"web": []}})]


def indexes(folder):
    """The cassettes of `INDEXES`: asked as often as the research looks for something."""
    out = []
    for name, which, path, answer in INDEXES:
        (folder / f"{name}.http").write_text("HTTP/2 200\ncontent-type: application/json; charset=utf-8\n\n" + json.dumps(answer) + "\n", newline="\n")
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "Firecrawl lookup, {which} index, with nothing found"\norigin = "written"\ncapture = false\n'
                   f'why_not_captured = "the capture run holds no Firecrawl key, and the call itself is captured in firecrawl.toml"\n\n[[cassette.step]]\n'
                   f'method = "GET"\nhost = "api.firecrawl.dev"\npath = "/v2/search/{path}"\nmany = true\nanswer = "e2e/qa/cassettes/answers/channels/{name}.http"\n')
    return out


def timed(text):
    """Each word of `text` with when it is said, evenly over ten seconds and a half."""
    each, out, at = 10.5 / len(text), [], 0
    for word in text.split(" "):
        out.append((word, round(at * each, 3), round((at + len(word)) * each, 3)))
        at += len(word) + 1
    return out


def aligned(text):
    each = 10.5 / len(text)
    letters = [{"text": letter, "start": round(at * each, 3), "end": round((at + 1) * each, 3)} for at, letter in enumerate(text)]
    return {"characters": letters, "words": [{"text": word, "start": start, "end": end, "loss": 0.02} for word, start, end in timed(text)], "loss": 0.02}


def heard(text):
    out = []
    for word, start, end in timed(text):
        if out:
            out.append({"text": " ", "start": out[-1]["end"], "end": start, "type": "spacing"})
        out.append({"text": word, "start": start, "end": end, "type": "word", "speaker_id": None, "logprob": -0.02})
    return {"language_code": "eng", "language_probability": 0.99, "text": text, "words": out}


def voiced(folder):
    """The cassettes of `SAID`, their answers written to `folder`."""
    text, out = scene_texts.SATELLITE, []
    answers = {"satellite-aligned": aligned(text), "satellite-heard": heard(text), "satellite-heard-other": heard(text.replace("whisper across", "listen across"))}
    for name, call, path, body, media in SAID:
        answer = "crates/ai/tests/fixtures/elevenlabs/voice-changer-audio.http"
        if name in answers:
            answer = f"e2e/qa/cassettes/answers/channels/{name}.http"
            head = "HTTP/2 200\ncontent-type: application/json; charset=utf-8\n\n"
            (folder / f"{name}.http").write_text(head + json.dumps(answers[name], separators=(",", ":")) + "\n", newline="\n")
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "ElevenLabs {call}"\norigin = "written"\ncapture = false\n'
                   f'why_not_captured = "the words of a journey: each of these calls is captured in elevenlabs.toml"\n\n[[cassette.step]]\n'
                   f'method = "POST"\nhost = "api.elevenlabs.io"\npath = "{path}"\n' + (f"body = {{ {body} }}\n" if body else "")
                   + f'answer = "{answer}"\n' + (f'media = {{ file = "e2e/qa/cassettes/media/{media}" }}\n' if media else ""))
    # The same narration, billed above its letters: what the check after it may still spend is gone.
    said = (HERE / "scenes/voice-satellite.http").read_text().replace("character-cost: 143", "character-cost: 200")
    (folder / "voice-satellite-dear.http").write_text(said, newline="\n")
    out.append("""[[cassette]]
id = "voice-satellite-dear"
call = "ElevenLabs narration billed for more than its letters"
origin = "written"
capture = false
why_not_captured = "the words of a journey: the call itself is captured as elevenlabs-speech"

[[cassette.step]]
method = "POST"
host = "api.elevenlabs.io"
path = "/v1/text-to-speech/{voice}/with-timestamps"
body = { "/text" = { contains = "A satellite as small as a car left for" } }
answer = "e2e/qa/cassettes/answers/channels/voice-satellite-dear.http"
media = { file = "e2e/qa/cassettes/media/voice-satellite.mp3", at = "/audio_base64" }
""")
    return out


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
    for name, said_of, wait in (("dossier-research", "", ""), ("dossier-research-slow", ", slowly", "wait_ms = 20000\n")):
        out.append(f"""[[cassette]]
id = "{name}"
call = "Claude research of a dossier{said_of}"
origin = "written"
capture = false
why_not_captured = "the words of a journey: the call itself is captured as claude-research"

[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = {{ "/model" = "claude-opus-{{version}}", "/tools" = {{ contains = "web_search" }} }}
{wait}answer = "e2e/qa/cassettes/answers/channels/dossier-research.http"
""")
    for name, call, says in ANSWERS:
        head = "HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n"
        (folder / f"{name}.http").write_text(head + texts.claude(name, json.dumps(says, ensure_ascii=False)), newline="\n")
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "{texts.WHO["claude"]} {call}"\norigin = "written"\ncapture = false\n'
                   f'why_not_captured = "the words of a journey: the call itself is captured once for each provider"\n\n[[cassette.step]]\n'
                   f'{texts.request("claude", call)}answer = "e2e/qa/cassettes/answers/channels/{name}.http"\n')
    out.append(slow_clip())
    out += voiced(folder) + indexes(folder)
    (HERE.parent / "channels.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
