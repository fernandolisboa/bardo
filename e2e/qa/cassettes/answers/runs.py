#!/usr/bin/env python3
"""Writes what a video that runs ahead is given from its script on: `runs/*.http`, `../runs.toml` and `../media/voice-cosmonaut.mp3`.

    python3 e2e/qa/cassettes/answers/runs.py

The video is "The cosmonaut who was erased" of the showcase, which has no
script yet: the script, its voice with the time of each letter, the plan of
its scenes, their pictures and its post texts, each fit for the one before.
It needs `espeak-ng` and `ffmpeg`.
"""

import json
import re
import subprocess
import tempfile
import wave
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT, MEDIA = HERE / "runs", HERE.parent / "media"
RATE, PAUSE = 22050, 0.35

SCRIPT = (
    "In 1961 the first Soviet cosmonauts posed for a photograph by the Black Sea. Years later the same picture was printed in a "
    "book, and one man was gone. His name was Grigori Nelyubov. He was one of the best of them, and he was sure he would fly. "
    "One night, at a railway station, he argued with a patrol. He was told to apologize, and he refused. He never flew. They "
    "sent him to a base in the far east, where few believed he had ever been a cosmonaut. He died in 1966. Somebody painted "
    "over the place where he had stood. But the first print survived, and he is still in it."
)


def scene(first, prompt, motion="Slow push in"):
    return {"first_sentence": first, "place": -1, "prompt": prompt, "cast": [], "motion": motion, "objects": [], "props": [],
            "continues": False, "camera": {"position": "", "lens": "", "move": "", "learns": ""}}


PLAN = {
    "story": "A group portrait loses a man, his story is told, and the first print gives him back.",
    "cast": [], "places": [], "props": [],
    "scenes": [
        scene(0, "A group of men in light summer clothes on the steps of a seaside villa, seen from behind the photographer, 1961"),
        scene(1, "An open book on a table, a group photograph with an empty place between two men"),
        scene(3, "A flight helmet on a bench under a single lamp"),
        scene(4, "A railway station at night, two lamps in the fog, an empty platform"),
        scene(7, "A lone hut at the edge of a snowy airfield in the far east"),
        scene(9, "The tip of a fine brush over a photograph, close"),
        scene(10, "An old photographic print held up to a window, the light coming through it"),
    ],
}

TITLES = ["The cosmonaut they painted out of history", "One man vanished from this photograph", "Who was erased from the 1961 cosmonauts?"]


def post(network, title, description, tags=("space", "history", "cosmonauts"), other=None):
    return {"network": network, "title": title, **({"other_titles": other} if other is not None else {}), "description": description, "tags": list(tags)}


YOUTUBE = post("youtube", TITLES[0], "In 1961 the first Soviet cosmonauts posed by the Black Sea. Years later one of them was missing from the picture. "
               "This is what happened to Grigori Nelyubov.", other=TITLES[1:])
TIKTOK = post("tiktok", "", "He was sure he would fly. Then they painted him out of the picture. Did you know his name?", ("space", "history", "cosmonaut"))
REELS = post("instagram_reels", "", "One photograph, two versions, and a man who is only in the first.", ("space", "history", "reels"))
X = post("x", "", "They painted a cosmonaut out of a photograph. The first print survived.", ("space",))
KICK = post("kick", TITLES[1], "The story of Grigori Nelyubov, the cosmonaut who was erased.")

# The same of "The probe that never came back", TikTok's text over its limit.
PROBE_TIKTOK = post("tiktok", "", " ".join(["It left in 1977 and went quiet. Then, one morning, it answered."] * 40), ("space", "probe"))
PROBE = [
    post("youtube", "A probe went silent. This is who heard it", "In 1977 a small probe left Earth on a mission nobody expected to last. Decades later "
         "the antennas heard it again.", ("space", "history", "voyager"), other=["The quiet morning a lost probe phoned home", "What a forgotten probe said"]),
    PROBE_TIKTOK,
    post("instagram_reels", "", "Decades of silence, then a voice from the dark.", ("space", "history", "reels")),
    post("x", "", "A probe went quiet in 1977. Decades later the antennas heard it again.", ("space",)),
    post("kick", "A probe went silent. This is who heard it", "The story of the probe that never came back, and of who was listening."),
]
PROBE_SHORT = [*(text for text in PROBE if text is not PROBE_TIKTOK), post("tiktok", "", "Nobody expected it to answer. It did.", ("space", "probe"))]

MUSIC = "Slow, sparse documentary score for a story of 1961. Low strings, a distant piano, a muted pulse under it. Melancholy, never grand. No vocals."

BATCH_NOTES = {"findings": [
    {"text": 2, "kind": "wasted_line", "weight": "minor",
     "what": "The text says what the whole talk is, not what happens in this piece.",
     "why": "Who stops on a short video wants to know what it shows.", "mend": "Say what the room saw on the screen."}]}
NOTES = {"findings": [
    {"text": 1, "kind": "broken_promise", "weight": "serious", "what": "The title says he vanished, and the video never says who removed him.",
     "why": "Who clicks for the answer leaves without it.", "mend": "Promise the story of the man, not of the brush."},
    {"text": 1, "kind": "wasted_line", "weight": "minor", "what": "The first line gives the year and the place before the man.",
     "why": "The first line is what shows before the post is opened.", "mend": "Start with the name."},
]}


def sentences(text):
    return [found.group(0) for found in re.finditer(r"[^.?!]+[.?!]\s*", text)]


def voice(text, name):
    """Reads `text` into a file, and answers as ElevenLabs does: when each letter is said."""
    sound, told = b"\0\0" * int(RATE * 0.2), []
    for line in sentences(text):
        with tempfile.NamedTemporaryFile(suffix=".wav") as made:
            subprocess.run(["espeak-ng", "-v", "en-us+m3", "-s", "158", "-z", "-w", made.name, line.strip()], check=True)
            with wave.open(made.name) as said:
                frames = said.readframes(said.getnframes())
        start = len(sound) / 2 / RATE
        sound += frames
        end = len(sound) / 2 / RATE
        letters, gap = len(line.rstrip()), len(line) - len(line.rstrip())
        step = (end - start) / letters
        told += [(letter, start + n * step, start + (n + 1) * step) for n, letter in enumerate(line.rstrip())]
        told += [(" ", end, end + PAUSE)] * gap
        sound += b"\0\0" * int(RATE * PAUSE)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "s16le", "-ar", str(RATE), "-ac", "1", "-i", "-", "-map_metadata", "-1",
                    "-fflags", "+bitexact", "-flags:a", "+bitexact", "-b:a", "48k", MEDIA / name], input=sound, check=True)
    timing = {"characters": [letter for letter, _, _ in told], "character_start_times_seconds": [round(at, 3) for _, at, _ in told],
              "character_end_times_seconds": [round(at, 3) for _, _, at in told]}
    return {"audio_base64": "", "alignment": timing, "normalized_alignment": timing}


def event(name, data):
    return f"event: {name}\ndata: {json.dumps(data, ensure_ascii=False, separators=(',', ':'))}\n\n"


def claude(name, text):
    """A text of Claude's, streamed."""
    usage = {"input_tokens": 1460, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 1}
    out = event("message_start", {"type": "message_start", "message": {
        "id": f"msg_01{''.join(part.title() for part in name.split('-'))}", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
        "content": [], "stop_reason": None, "stop_sequence": None, "usage": usage}})
    out += event("content_block_start", {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}})
    for at in range(0, len(text), 60):
        out += event("content_block_delta", {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text[at:at + 60]}})
    out += event("content_block_stop", {"type": "content_block_stop", "index": 0})
    out += event("message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None},
                                   "usage": {"output_tokens": len(text) // 4 + 320}})
    return out + event("message_stop", {"type": "message_stop"})


SCHEMA = "/output_config/format/schema/properties"
# id, the call, words of its instructions no other call has, the fields of its JSON that tell it, what it says,
# and how long it takes when that matters.
TEXTS = [
    ("run-script", "Claude script of the cosmonaut's video", "You write narration scripts", {}, SCRIPT),
    ("run-plan", "Claude scene plan of the cosmonaut's narration, seven scenes", "You plan the visuals of a faceless YouTube video",
     {f"{SCHEMA}/scenes": "{ present = true }"}, PLAN),
    ("run-posts", "Claude post texts of the cosmonaut's video on five networks", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"}, {"posts": [YOUTUBE, TIKTOK, REELS, X, KICK]}),
    ("run-posts-slow", "Claude post texts of the cosmonaut's video, slow enough to be looked at while they are written", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"}, {"posts": [YOUTUBE, TIKTOK, REELS, X, KICK]}, 10_000),
    ("run-posts-probe-long", "Claude post texts of the probe's video, TikTok's over its limit", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"}, {"posts": PROBE}),
    ("run-posts-probe", "Claude post texts of the probe's video, every one within its limit", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"}, {"posts": PROBE_SHORT}),
    ("run-posts-waiting", "The same, slow enough for the accounts of the video to change meanwhile", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"}, {"posts": PROBE_SHORT}, 60_000),
    ("run-posts-long", "Claude post texts of the cosmonaut's video, TikTok's over its limit", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"},
     {"posts": [YOUTUBE, {**TIKTOK, "description": " ".join([TIKTOK["description"]] * 48)}, REELS, X, KICK]}),
    ("run-posts-no-tiktok", "Claude post texts of the cosmonaut's video with none for TikTok", None,
     {f"{SCHEMA}/posts": "{ present = true }", f"{SCHEMA}/ad": "{ present = false }"}, {"posts": [YOUTUBE, REELS, X, KICK]}),
    ("run-post-notes", "Claude check of the post texts of the cosmonaut's video: one serious note and one minor", None,
     {f"{SCHEMA}/findings": "{ present = true }"}, NOTES),
    ("run-batch-notes", "Claude check of the post texts of a highlight: one note, on its text for TikTok", None,
     {f"{SCHEMA}/findings": "{ present = true }"}, BATCH_NOTES),
    ("run-music-prompt", "Claude music prompt of the cosmonaut's video", "You write prompts for AI music tools", {}, MUSIC),
]
WHY = 'origin = "written"\ncapture = false\nwhy_not_captured = "the words of a journey: the call itself is captured once for each provider"\n'


def main():
    OUT.mkdir(exist_ok=True)
    for old in OUT.glob("*.http"):
        old.unlink()
    out = ["# What a video that runs ahead is given from its script to its posts.\n# Written by `answers/runs.py`: change it there.\n"]
    for name, call, told, fields, says, *wait in TEXTS:
        text = says if isinstance(says, str) else json.dumps(says, ensure_ascii=False)
        (OUT / f"{name}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude(name, text), newline="\n")
        body = {"/model": '"claude-opus-{version}"', **({"/system": f'{{ contains = "{told}" }}'} if told else {}), **fields}
        body = ", ".join(f'"{pointer}" = {value}' for pointer, value in body.items())
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "{call}"\n{WHY}\n[[cassette.step]]\nmethod = "POST"\nhost = "api.anthropic.com"\n'
                   f'path = "/v1/messages"\nbody = {{ {body} }}\nanswer = "e2e/qa/cassettes/answers/runs/{name}.http"\n' + "".join(f"wait_ms = {ms}\n" for ms in wait))
    spoken = json.dumps(voice(SCRIPT, "voice-cosmonaut.mp3"), ensure_ascii=False, separators=(",", ":"))
    (OUT / "run-voice.http").write_text(f"HTTP/2 200\ncontent-type: application/json; charset=utf-8\ncharacter-cost: {len(SCRIPT)}\n\n{spoken}\n", newline="\n")
    out.append(f"""[[cassette]]
id = "run-voice"
call = "ElevenLabs narration with its timings, of the script run-script answers"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.elevenlabs.io"
path = "/v1/text-to-speech/{{voice}}/with-timestamps"
body = {{ "/text" = {{ contains = "first Soviet cosmonauts" }} }}
answer = "e2e/qa/cassettes/answers/runs/run-voice.http"
media = {{ file = "e2e/qa/cassettes/media/voice-cosmonaut.mp3", at = "/audio_base64" }}
""")
    out.append(f"""[[cassette]]
id = "run-picture"
call = "Gemini picture on Nano Banana 3, for a vertical video"
{WHY}
[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/models/gemini-nano-banana-3:generateContent"
answer = "crates/ai/tests/fixtures/gemini/generate-image-nano-banana-3.http"
media = {{ file = "e2e/qa/cassettes/media/picture-tall.png", at = "/candidates/0/content/parts/2/inlineData/data" }}
""")
    (HERE.parent / "runs.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
