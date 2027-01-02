#!/usr/bin/env python3
"""Reads the journeys' narrations aloud: `../media/voice-*`, and the answers
that hold when each letter or word is said, `voice/*`.

    python3 e2e/qa/cassettes/answers/voices.py     # espeak-ng and ffmpeg on PATH

Each sentence is read by itself and followed by a pause, so the sound is
quiet where a wave has to show it, and its letters share its time.
"""

import json
import re
import subprocess
import tempfile
import wave
from pathlib import Path

from texts import MOON, PROBE_PT

HERE = Path(__file__).resolve().parent
MEDIA = HERE.parent / "media"
RATE = 22050
PAUSE = 0.5

NEPTUNE = (HERE / "neptune.txt").read_text()
# The most characters ElevenLabs reads at once: Bardo asks for a longer text in parts.
PART = 5000
# What a narrator says when it is heard from its screen, in each language.
SAMPLES = {
    "sample": "Hi, I'm the narrator of this channel. This is how I sound with these settings.",
    "sample-pt": "Olá, eu sou a voz deste canal. É assim que eu soo com estes ajustes.",
}
EDITED = MOON + " Say goodnight to it."
# The same script at twice its length, and at two sentences.
TWICE = f"{MOON} {MOON}"
SHORT = "Every year the Moon slips a little farther from us. It will never be this close again."
# What a narration's check has to find, and what it has to leave alone: a year,
# an amount, a title and a hyphen are written otherwise by who listens.
COIN = (
    "In 1943 the Mint struck a steel cent worth US$ 5 today. Dr. Amelia Voss kept one in a well-worn box for forty years.\n\n"
    "Nobody asked her about it. Then a dealer in Tucson read her letter twice. He drove all night to see the coin.\n\nIt was copper."
)
# Full stops that end no sentence, and some that do (#1050).
WORTH = "It is worth US$ 5 today. Dr. Amelia Voss kept one. She met J. Hall at 5 p.m. Then she left."
# The probe's script as a scene plan of 0.9.0 cut it, with a scene that starts after "Dr.".
WHITFIELD = (
    "In 1977 a small probe left Earth on a mission nobody expected to last. It crossed the orbit of Mars within a year. "
    "When the signal failed, Dr. Whitfield listened every night for a voice from the dark. Decades later, one quiet morning, "
    "the antennas heard it again."
)
# What is really said: a word skipped, one twice, one in another's place, a
# sentence cut, and a silence before the last word.
COIN_SAID = [
    ("In nineteen forty-three the Mint struck a steel cent worth five dollars today.", PAUSE),
    ("Doctor Amelia Foss kept one in a well worn box for years.", PAUSE),
    ("Nobody asked her about about it.", PAUSE),
    ("Then a dealer in Tucson read her ladder twice.", PAUSE),
    ("He drove all night.", PAUSE),
    ("It was", 4.2),
    ("copper.", PAUSE),
]


def sentences(text):
    """The text's sentences, each with the space or the break after it."""
    out, start = [], 0
    for found in re.finditer(r"(?<!Dr)(?<!\bJ)[.?!](\s+|$)", text):
        out.append(text[start:found.end()])
        start = found.end()
    assert start == len(text), text[start:]
    return out


def read(lines, voice="en-us+m3"):
    """The sound of `lines`, each (words, pause after it), and when each is said."""
    sound, spans = b"\0\0" * int(RATE * 0.2), []
    for words, pause in lines:
        with tempfile.NamedTemporaryFile(suffix=".wav") as made:
            subprocess.run(["espeak-ng", "-v", voice, "-s", "158", "-z", "-w", made.name, words.strip()], check=True)
            with wave.open(made.name) as said:
                frames = said.readframes(said.getnframes())
        start = len(sound) / 2 / RATE
        sound += frames
        spans.append((start, len(sound) / 2 / RATE))
        sound += b"\0\0" * int(RATE * pause)
    return sound, spans


def save(sound, name, *options):
    raw = ["-f", "s16le", "-ar", str(RATE), "-ac", "1", "-i", "-"]
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *raw, "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact",
                    *options, MEDIA / name], input=sound, check=True)


def letters(lines, spans):
    """When each letter is said; what parts two sentences takes the pause."""
    out = []
    for at, (line, (start, end)) in enumerate(zip(lines, spans)):
        said = line.rstrip()
        step = (end - start) / len(said)
        out += [(letter, start + n * step, start + (n + 1) * step) for n, letter in enumerate(said)]
        gap = len(line) - len(said)
        until = spans[at + 1][0] if at + 1 < len(lines) else end
        out += [(letter, end + n * (until - end) / gap, end + (n + 1) * (until - end) / gap) for n, letter in enumerate(line[len(said):])]
    return out


def words(lines, spans):
    """When each word is said."""
    out, word = [], None
    for letter, start, end in letters(lines, spans):
        if letter.isspace():
            word = None
        elif word is None:
            word = [letter, start, end]
            out.append(word)
        else:
            word[0] += letter
            word[2] = end
    return out


def answer(name, body):
    text = json.dumps(body, ensure_ascii=False, separators=(",", ":"))
    head = "HTTP/2 200\ncontent-type: application/json; charset=utf-8\n"
    if "alignment" in body:
        head += f"character-cost: {len(body['alignment']['characters'])}\n"
    (HERE / "voice" / f"{name}.http").write_text(f"{head}\n{text}\n", newline="\n")


def timed(text, voice="en-us+m3"):
    """ElevenLabs' answer to a text read with its timings."""
    lines = sentences(text)
    sound, spans = read([(line, PAUSE) for line in lines], voice)
    told = letters(lines, spans)
    alignment = {
        "characters": [letter for letter, _, _ in told],
        "character_start_times_seconds": [round(start, 3) for _, start, _ in told],
        "character_end_times_seconds": [round(end, 3) for _, _, end in told],
    }
    return sound, {"audio_base64": "", "alignment": alignment, "normalized_alignment": alignment}


def heard(lines, spans):
    """The words as ElevenLabs' transcriber answers them."""
    out = []
    for word, start, end in words(lines, spans):
        if out:
            out.append({"text": " ", "start": out[-1]["end"], "end": round(start, 3), "type": "spacing"})
        out.append({"text": word, "start": round(start, 3), "end": round(end, 3), "type": "word", "speaker_id": None, "logprob": -0.02})
    return {"language_code": "eng", "language_probability": 0.99, "text": "".join(lines), "words": out}


def transcribed(said):
    """The words as Gemini's transcriber answers them."""
    text, notes, at = " ".join(word for word, _, _ in said), [], 0
    for word, start, end in said:
        notes.append({"type": "word_info", "text": word, "speaker": "spk:0", "language_code": "en", "start_index": at,
                      "end_index": at + len(word.encode()), "start_offset": f"{start:.3f}s", "end_offset": f"{end:.3f}s"})
        at += len(word.encode()) + 1
    said = {"type": "model_output", "content": [{"type": "text", "text": text, "annotations": notes}]}
    usage = {"total_input_tokens": 1600, "input_tokens_by_modality": [{"modality": "audio", "tokens": 1600}], "total_output_tokens": 190,
             "total_tokens": 1790}
    return {"id": "v1_voiceMoonHeard", "status": "completed", "model": "gemini-transcribe-1", "object": "interaction", "steps": [said],
            "usage": usage}


def heard_long():
    """What is heard in fourteen and a half minutes of `seed-recording`'s: the two parts of Neptune and the first again."""
    said, ends = [], []
    for n in (1, 2, 1):
        body = (HERE / "voice" / f"elevenlabs-neptune-{n}.http").read_text().split("\n\n", 1)[1]
        told = json.loads(body)["alignment"]
        sound = MEDIA / f"voice-neptune-{n}.mp3"
        length = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", sound],
                                check=True, capture_output=True, text=True).stdout
        text, start = "".join(told["characters"]), ends[-1] if ends else 0
        for word in re.finditer(r"\S+", text):
            first, last = word.start(), word.end() - 1
            said.append((word[0], start + told["character_start_times_seconds"][first], start + told["character_end_times_seconds"][last]))
        ends.append(start + float(length))
    return said


def aligned(lines, spans):
    """A recording's letters and words as ElevenLabs times them against the script."""
    def told(found):
        return [{"text": text, "start": round(start, 3), "end": round(end, 3)} for text, start, end in found]
    return {"characters": told(letters(lines, spans)), "words": [dict(word, loss=0.02) for word in told(words(lines, spans))], "loss": 0.02}


def main():
    (HERE / "voice").mkdir(exist_ok=True)
    small = ("-ar", "44100", "-c:a", "libmp3lame", "-b:a", "32k", "-write_xing", "0", "-id3v2_version", "0")
    for name, text in [("moon", MOON), ("moon-edited", EDITED), ("moon-twice", TWICE), ("moon-short", SHORT),
                       ("worth", WORTH), ("whitfield", WHITFIELD)]:
        sound, body = timed(text)
        save(sound, f"voice-{name}.mp3", *small)
        answer(f"elevenlabs-{name}", body)
    for name, text in SAMPLES.items():
        sound, body = timed(text, "pt-br" if name.endswith("pt") else "en-us+m3")
        save(sound, f"voice-{name}.mp3", *small)
        answer(f"elevenlabs-{name}", body)
    sound, body = timed(" ".join(PROBE_PT["sentences"]), "pt-br")
    save(sound, "voice-probe-pt.mp3", *small)
    answer("elevenlabs-probe-pt", body)
    save(read([(SAMPLES["sample"], PAUSE)])[0], "voice-sample.wav", "-ar", "8000")
    # Where Bardo cuts a text that is too long: at the last break of a part.
    cut = NEPTUNE.rindex("\n\n", 0, PART)
    for n, text in enumerate([NEPTUNE[:cut], NEPTUNE[cut + 2:].rstrip()], 1):
        sound, body = timed(text)
        save(sound, f"voice-neptune-{n}.mp3", "-ar", "22050", "-c:a", "libmp3lame", "-b:a", "16k", "-write_xing", "0", "-id3v2_version", "0")
        answer(f"elevenlabs-neptune-{n}", body)
    lines = sentences(MOON)
    sound, spans = read([(line, PAUSE) for line in lines])
    save(sound, "voice-moon.wav", "-ar", "8000")
    answer("gemini-moon-heard", transcribed(words(lines, spans)))
    answer("gemini-neptune-heard", transcribed(heard_long()))
    answer("elevenlabs-moon-aligned", aligned(lines, spans))
    # Said one way, written another: the seed saves the narration by its text,
    # with the letters of each sentence over the time of what is said.
    sound, spans = read(COIN_SAID)
    save(sound, "voice-coin.mp3", *small)
    answer("elevenlabs-coin-heard", heard([f"{line} " for line, _ in COIN_SAID], spans))
    told = [(letter, round(start, 3), round(end, 3)) for letter, start, end in letters([*sentences(COIN)[:-1], "It was ", "copper."], spans)]
    (HERE / "voice" / "coin.json").write_text(json.dumps({"text": COIN, "letters": told}, separators=(",", ":")) + "\n", newline="\n")
    # The same script with a sentence more, read with no slip.
    sound, body = timed(COIN + " It always was.")
    save(sound, "voice-coin-edited.mp3", *small)
    answer("elevenlabs-coin-edited", body)


if __name__ == "__main__":
    main()
