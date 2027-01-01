#!/usr/bin/env python3
"""Writes what a loose ad is given on its way to its files: `loose-ad/*.http`, `../loose-ad.toml` and `../media/voice-loose-ad.mp3`.

    python3 e2e/qa/cassettes/answers/loose_ad.py

The ad is of the showcase's lamp. Its plan is `scenes-plan-ad`, which has a
scene for each of these five sentences. It needs `espeak-ng` and `ffmpeg`.
"""

import json
from pathlib import Path

from runs import SCHEMA, WHY, claude, voice

HERE = Path(__file__).resolve().parent
OUT = HERE / "loose-ad"
SCRIPT = ("Your desk at eleven at night feels like an office. Turn the ring of the Orbit Desk Lamp, and it becomes a small planet. "
          "It has three light colors. It runs on USB-C and ships in two days. Get yours at the link.")
CLAIMS = {"statements": [
    {"sentence": 3, "says": "three light colors", "claim": 1},
    {"sentence": 4, "says": "powered by USB-C", "claim": 2},
    {"sentence": 4, "says": "ships in two days", "claim": 3},
]}
TEXTS = [
    ("loose-ad-script", "Claude script of a loose ad", "You write the narration of short video ads", {}, SCRIPT),
    ("loose-ad-claims", "Claude claims check of a loose ad's script, every statement backed", "You check the narration of a video ad",
     {f"{SCHEMA}/statements": "{ present = true }"}, json.dumps(CLAIMS)),
]


def main():
    OUT.mkdir(exist_ok=True)
    out = ["# A loose ad from its script to its narration (#416). Written by answers/loose_ad.py.\n"]
    for name, call, system, fields, text in TEXTS:
        (OUT / f"{name}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude(name, text), newline="\n")
        body = ", ".join(['"/model" = "claude-opus-{version}"', f'"/system" = {{ contains = {json.dumps(system)} }}', *(f'"{key}" = {value}' for key, value in fields.items())])
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "{call}"\n{WHY}\n[[cassette.step]]\nmethod = "POST"\nhost = "api.anthropic.com"\npath = "/v1/messages"\n'
                   f'body = {{ {body} }}\nanswer = "e2e/qa/cassettes/answers/loose-ad/{name}.http"\n')
    spoken = json.dumps(voice(SCRIPT, "voice-loose-ad.mp3"), ensure_ascii=False, separators=(",", ":"))
    (OUT / "loose-ad-voice.http").write_text(f"HTTP/2 200\ncontent-type: application/json; charset=utf-8\ncharacter-cost: {len(SCRIPT)}\n\n{spoken}\n", newline="\n")
    out.append(f'''[[cassette]]
id = "loose-ad-voice"
call = "ElevenLabs narration of a loose ad, with the time of each letter"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.elevenlabs.io"
path = "/v1/text-to-speech/{{voice}}/with-timestamps"
body = {{ "/text" = {{ contains = "feels like an office" }} }}
answer = "e2e/qa/cassettes/answers/loose-ad/loose-ad-voice.http"
media = {{ file = "e2e/qa/cassettes/media/voice-loose-ad.mp3", at = "/audio_base64" }}
''')
    (HERE.parent / "loose-ad.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
