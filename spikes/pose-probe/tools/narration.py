"""A stand-in narration with word timings for the sample clips, made on the
computer with espeak-ng so nothing is paid for.

Each phrase (the text between punctuation marks) is spoken on its own, and
its words are timed in proportion to how long each takes spoken alone. That
is close to what a narration provider's alignment gives, not equal to it.

    python tools/narration.py clips.toml <character> out-folder

writes <character>.wav and <character>.json (the lines, each with its pose
and its words' start and end in seconds).
"""

import json
import re
import subprocess
import sys
import tempfile
import tomllib
import wave
from pathlib import Path

import numpy as np

RATE = 22050
SPEED = "165"  # words a minute, a narration's usual pace
PHRASE_GAP = 0.22
LINE_GAP = 0.45


def speak(text: str) -> np.ndarray:
    """The text spoken, with the silence at both ends cut."""
    with tempfile.NamedTemporaryFile(suffix=".wav") as file:
        subprocess.run(["espeak-ng", "-v", "en-us", "-s", SPEED, "-w", file.name, text], check=True)
        with wave.open(file.name) as sound:
            assert sound.getframerate() == RATE and sound.getnchannels() == 1
            samples = np.frombuffer(sound.readframes(sound.getnframes()), dtype=np.int16)
    loud = np.nonzero(np.abs(samples) > 300)[0]
    return samples[loud[0] : loud[-1] + 1] if len(loud) else samples[:0]


def main() -> None:
    clips, character, out = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    out.mkdir(parents=True, exist_ok=True)
    script = tomllib.loads(Path(clips).read_text())[character]["lines"]
    audio = [np.zeros(int(RATE * 0.3), dtype=np.int16)]
    at = 0.3
    lines = []
    for line in script:
        entry = {"pose": line["pose"], "start": at, "words": []}
        if "pause" in line:
            audio.append(np.zeros(int(RATE * line["pause"]), dtype=np.int16))
            at += line["pause"]
        for phrase in filter(None, (part.strip() for part in re.split(r"[,.;:!?]", line.get("text", "")))):
            spoken = speak(phrase)
            words = phrase.split()
            alone = [max(len(speak(word)), 1) for word in words]
            scale = len(spoken) / RATE / sum(alone)
            start = at
            for word, length in zip(words, alone):
                end = start + length * scale
                entry["words"].append({"text": word, "start": round(start, 3), "end": round(end, 3)})
                start = end
            audio.append(spoken)
            audio.append(np.zeros(int(RATE * PHRASE_GAP), dtype=np.int16))
            at += len(spoken) / RATE + int(RATE * PHRASE_GAP) / RATE
        lines.append(entry)
        audio.append(np.zeros(int(RATE * (LINE_GAP - PHRASE_GAP)), dtype=np.int16))
        at += int(RATE * (LINE_GAP - PHRASE_GAP)) / RATE
    samples = np.concatenate(audio)
    with wave.open(str(out / f"{character}.wav"), "wb") as sound:
        sound.setnchannels(1)
        sound.setsampwidth(2)
        sound.setframerate(RATE)
        sound.writeframes(samples.tobytes())
    seconds = len(samples) / RATE
    (out / f"{character}.json").write_text(json.dumps({"seconds": round(seconds, 3), "lines": lines}, indent=1))
    print(f"{character}: {seconds:.1f} s, {sum(len(line['words']) for line in lines)} words")


if __name__ == "__main__":
    main()
