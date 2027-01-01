"""Makes the performance recordings of the capture journeys, and the recorded
ElevenLabs answers that go with each.

    python3 make.py WORK_DIR [FFMPEG]

WORK_DIR keeps the three sources (420 MB, fetched once, checked by SHA-256).
FFMPEG needs libx264 and libmp3lame: Bardo's own ffmpeg has neither.

The people are the sources' own, as they were filmed: clips are cut, cropped
and joined, and nobody's face, body or movement is changed. README.md says
what each recording is for.

A transcription and an alignment must hold the script's own words, so the
words' times are made here: a sentence fills its share of the recording, with
pauses only between sentences. The sound is the recording's own, so a mouth
and its voice move together; what it says is not the script.
"""

import hashlib
import json
import pathlib
import subprocess
import sys
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
CASSETTES = HERE.parent / "cassettes"

NASA = "https://images-assets.nasa.gov/video"
SOURCES = {
    "seated": (
        f"{NASA}/GSFC_20180124_m12825_SarahJones/GSFC_20180124_m12825_SarahJones~orig.mp4",
        "498202e269ecd7d34ce7037faf49dd6e4590240b68226ff395afdf21160285b9",
    ),
    "standing": (
        f"{NASA}/GSFC_20180124_m12825_Katelynn_Greer/GSFC_20180124_m12825_Katelynn_Greer~orig.mp4",
        "0ff5cf853ec973e1118c223a91f27966d123080a9531fec78599380f001f0279",
    ),
    "room": (
        f"{NASA}/jsc2021m000184__Artemis-1_Flight-Control-Room_Simulation_B-roll_211101/"
        "jsc2021m000184__Artemis-1_Flight-Control-Room_Simulation_B-roll_211101~medium.mp4",
        "1e95a8b39e0f12862b3197f2d5a7df79c5284b48cd4004c6fc19c255fcc3deed",
    ),
}

# The crops: an upright one of the seated speaker, and landscape ones.
UPRIGHT = "crop=606:1078:1100:0,scale=720:1280"
STANDING = "crop=1024:576:896:180,scale=1280:720"
# Slides off the standing speaker and back.
LEAVES = (
    "crop=1024:576:'896-896*clip((t-1.6)/0.3,0,1)+896*clip((t-3.4)/0.3,0,1)':180,"
    "scale=1280:720"
)
TWO_PEOPLE = "crop=640:360:120:120,scale=1280:720"
AT_DESK = "crop=640:360:640:40,scale=1280:720"

# A recording: its frame rate, its clips (source, from, to, crop) and its
# script, a sentence with its seconds at a time.
RECORDINGS = {
    "upright": {
        "fps": "24",
        "clips": [
            ("seated", 7.1, 27.1, UPRIGHT),
            ("seated", 29.8, 44.8, UPRIGHT),
            ("seated", 48.0, 59.4, UPRIGHT),
            ("seated", 62.5, 68.9, UPRIGHT),
            ("seated", 7.1, 16.3, UPRIGHT),
        ],
        "script": [
            (6, "High above the clouds, the air grows thin and begins to glow at night."),
            (6, "Nobody on the ground can see it, so we built an instrument that could."),
            (6, "It watches one half of the planet, all day long, from the same spot."),
            (6, "Every half hour it sends home a new picture of that faint light."),
            (7, "The first pictures surprised everyone in the room, because the glow moved when the weather below it moved."),
            (
                31,
                "That one small surprise told us that storms near the ground can push on the edge of space, "
                "that a quiet morning over the ocean is not quiet at all a hundred miles higher up, "
                "that the signals your phone listens to must cross this restless layer on their way down to you, "
                "and that a patient eye in the right place, looking at the same thing for long enough, "
                "will sooner or later show you something nobody thought to ask",
            ),
        ],
    },
    "problems": {
        "fps": "24",
        "clips": [
            ("standing", 8.0, 12.0, STANDING),
            ("room", 100.0, 101.0, TWO_PEOPLE),
            ("standing", 25.0, 42.4, STANDING),
            ("room", 123.4, 128.0, AT_DESK),
            ("standing", 45.0, 49.0, STANDING),
            ("standing", 50.0, 55.0, LEAVES),
        ],
        "script": [
            (5, "A control room is never as calm as it looks."),
            (
                26,
                "Someone is always reading a number that nobody else has noticed yet, "
                "someone is always turning around to ask a question that cannot wait, "
                "and somewhere at the back a person with a cold coffee is writing down what everyone says, "
                "because in ten years that notebook will be the only proof of how it really went",
            ),
            (5, "Then the shift ends and the room is empty again."),
        ],
    },
    "short": {
        "fps": "24",
        "clips": [("seated", 7.1, 12.1, UPRIGHT)],
        "script": [(5, "This is the light nobody on the ground can see.")],
    },
    # The same, at the rate of film: under the 24 a second BytePlus takes.
    "short-film-rate": {
        "fps": "24000/1001",
        "clips": [("seated", 7.1, 12.1, UPRIGHT)],
        "script": None,
    },
}

# A picture: its source, its second and its crop.
PICTURES = {
    "portrait": ("seated", 8.0, "crop=720:1078:1040:0,scale=800:1198"),
    "set": ("room", 125.0, "crop=480:270:40:80,scale=1280:720"),
}


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as file:
        while chunk := file.read(1 << 20):
            digest.update(chunk)
    return digest.hexdigest()


def fetch(url, sha, dest):
    """Keeps the file only when its SHA-256 matches."""
    if dest.exists() and sha256(dest) == sha:
        return
    part = dest.with_name(dest.name + ".part")
    print(f"downloading {url}", flush=True)
    request = urllib.request.Request(url, headers={"User-Agent": "bardo-qa-recordings"})
    with urllib.request.urlopen(request) as answer, open(part, "wb") as file:
        while chunk := answer.read(1 << 20):
            file.write(chunk)
    got = sha256(part)
    if got != sha:
        part.unlink()
        sys.exit(f"{url}: SHA-256 {got}, expected {sha}")
    part.replace(dest)


def film(ffmpeg, work, name, recording):
    """The recording as an MP4 a phone could have made."""
    inputs, filters, joined = [], [], ""
    for index, (source, start, end, crop) in enumerate(recording["clips"]):
        length = end - start
        inputs += ["-ss", str(start), "-t", str(length), "-i", str(work / f"{source}.mp4")]
        filters.append(
            f"[{index}:v]setpts=PTS-STARTPTS,{crop},setsar=1,fps={recording['fps']},format=yuv420p[v{index}]"
        )
        if source == "room":
            # Its sound is the room's, or none: silence stands in.
            filters.append(f"anullsrc=r=48000:cl=mono,atrim=0:{length}[a{index}]")
        else:
            filters.append(f"[{index}:a]asetpts=PTS-STARTPTS,aresample=48000,pan=mono|c0=c0[a{index}]")
        joined += f"[v{index}][a{index}]"
    filters.append(f"{joined}concat=n={len(recording['clips'])}:v=1:a=1[v][a]")
    out = HERE / f"{name}.mp4"
    subprocess.run(
        [ffmpeg, "-v", "error", "-y", *inputs, "-filter_complex", ";".join(filters)]
        + ["-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-preset", "slow", "-crf", "29"]
        + ["-c:a", "aac", "-b:a", "64k", "-map_metadata", "-1", "-movflags", "+faststart", str(out)],
        check=True,
    )
    return out


def timed(script):
    """Each word with its start and end, in seconds."""
    words, at = [], 0.0
    for seconds, sentence in script:
        texts = (sentence if sentence[-1] in ".?!" else sentence + ".").split(" ")
        start, end = at + 0.1, at + seconds - 0.35
        gap = 0.04
        letters = sum(len(text) for text in texts)
        each = (end - start - gap * (len(texts) - 1)) / letters
        for text in texts:
            words.append((text, round(start, 3), round(start + each * len(text), 3)))
            start += each * len(text) + gap
        at += seconds
    return words


def answers(name, script):
    """The transcription and the alignment of the script."""
    words = timed(script)
    text = " ".join(word for word, _, _ in words)
    heard, letters = [], []
    for index, (word, start, end) in enumerate(words):
        if index:
            before = words[index - 1][2]
            heard.append(entry(" ", before, start, "spacing"))
            letters.append({"text": " ", "start": before, "end": start})
        heard.append(entry(word, start, end, "word"))
        each = (end - start) / len(word)
        for place, letter in enumerate(word):
            letters.append(
                {
                    "text": letter,
                    "start": round(start + each * place, 3),
                    "end": round(start + each * (place + 1), 3),
                }
            )
    write(
        f"capture-{name}-transcription.json",
        {"language_code": "eng", "language_probability": 0.98, "text": text, "words": heard},
    )
    write(
        f"capture-{name}-alignment.json",
        {
            "characters": letters,
            "words": [{"text": w, "start": s, "end": e, "loss": 0.1} for w, s, e in words],
            "loss": 0.1,
        },
    )
    (HERE / f"{name}.txt").write_text(text + "\n", encoding="utf-8", newline="\n")
    if name == "short":
        write(f"capture-{name}-transcription-google.json", google(text, words))


def google(text, words):
    """The same transcription as Gemini Transcribe answers it."""
    told, at = [], 0
    for word, start, end in words:
        size = len(word.encode())
        told.append(
            {
                "type": "word_info",
                "text": word,
                "language_code": "en",
                "start_index": at,
                "end_index": at + size,
                "start_offset": f"{start:.3f}s",
                "end_offset": f"{end:.3f}s",
            }
        )
        at += size + 1
    said = {"type": "text", "text": text, "annotations": told}
    return {
        "id": "v1_e2eCaptureShort",
        "status": "completed",
        "model": "gemini-transcribe-1",
        "object": "interaction",
        "steps": [{"type": "model_output", "content": [said]}],
    }


def entry(text, start, end, kind):
    return {"text": text, "start": start, "end": end, "type": kind, "speaker_id": None, "logprob": -0.01}


def write(name, value):
    text = json.dumps(value, separators=(",", ":"), ensure_ascii=False)
    (CASSETTES / "answers" / name).write_text(text + "\n", encoding="utf-8", newline="\n")


def main(work, ffmpeg="ffmpeg"):
    work = pathlib.Path(work)
    work.mkdir(parents=True, exist_ok=True)
    for name, (url, sha) in SOURCES.items():
        fetch(url, sha, work / f"{name}.mp4")
    for name, recording in RECORDINGS.items():
        made = film(ffmpeg, work, name, recording)
        if recording["script"] is None:
            continue
        answers(name, recording["script"])
        # What the voice change answers: the recording's own sound.
        subprocess.run(
            [ffmpeg, "-v", "error", "-y", "-i", str(made), "-vn", "-ar", "44100", "-ac", "1"]
            + ["-c:a", "libmp3lame", "-b:a", "48k", "-map_metadata", "-1"]
            + [str(CASSETTES / "media" / f"capture-{name}.mp3")],
            check=True,
        )
    for name, (source, at, crop) in PICTURES.items():
        subprocess.run(
            [ffmpeg, "-v", "error", "-y", "-ss", str(at), "-i", str(work / f"{source}.mp4")]
            + ["-vf", crop, "-frames:v", "1", "-q:v", "4", "-map_metadata", "-1", str(HERE / f"{name}.jpg")],
            check=True,
        )


if __name__ == "__main__":
    main(*sys.argv[1:])
