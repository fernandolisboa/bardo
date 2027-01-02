"""Writes what the providers answer about "The night shift at the dish", the
film the journeys of a highlight's cut start from (`bardo-e2e stage talk`):
`../highlight-edit.toml` with its texts, answers and sounds.

    python3 e2e/qa/cassettes/answers/night_shift.py <ffmpeg>

What is said, and when, is read from the stage's own list, so the two cannot
come apart: change a line there and run this again. A voice here is a tone for
each word, as in the film: another pitch is another voice, and the same words
keep their times.
"""

import array
import json
import math
import re
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
ROOT = HERE.parents[2]
RATE = 16_000
STAGE = (ROOT / "crates/e2e/src/seed/stage/talk.rs").read_text()


def lines(name):
    body = STAGE[STAGE.index(f"const {name}:") :]
    body = body[: body.index("\n];")]
    found = re.findall(r'Line\(\s*(\d),\s*"([^"]*)",\s*Shot::\w+,\s*([\d_]+),?\s*\)', body)
    return [(int(who), text, int(pause.replace("_", ""))) for who, text, pause in found]


def said(script, start):
    """The words of each line, as (word, from, to, who), as the stage has them."""
    at, out = start * 25, []
    for who, text, pause in script:
        words = []
        for word in text.split():
            if word == "~":
                at += 30
                continue
            lasts = 4 + len(word)
            words.append((word, at / 25, (at + lasts) / 25, who))
            at += lasts + 2
        at -= 2
        out.append(words)
        at += pause * 25 // 1_000
    return out


def sound(words, seconds, pitch, late=0.0):
    """A tone a word, `pitch` by who says it, all of it `late` seconds late."""
    out = array.array("h", bytes(2 * int(seconds * RATE)))
    for nth, (_, start, end, who) in enumerate(words):
        tone = pitch[who] * (1 + 0.06 * (nth * 7 % 5))
        first = int((start + late) * RATE)
        for n in range(int((end - start) * RATE)):
            if not 0 <= first + n < len(out):
                continue
            at = n / RATE
            edge = max(0.0, min(1.0, at / 0.004, (end - start - at) / 0.012))
            turn = math.tau * tone * at
            out[first + n] = int(9_000 * edge * (math.sin(turn) + 0.3 * math.sin(3 * turn)) / 1.3)
    return out


def encoded(samples, name, *how):
    to = HERE / "media" / name
    with tempfile.TemporaryDirectory() as folder:
        plain = Path(folder, "plain.wav")
        with wave.open(str(plain), "wb") as out:
            out.setnchannels(1)
            out.setsampwidth(2)
            out.setframerate(RATE)
            out.writeframes(samples.tobytes())
        subprocess.run([sys.argv[1], "-y", "-loglevel", "error", "-i", plain, "-map_metadata", "-1", *how, to], check=True)
    return f"e2e/qa/cassettes/media/{name}"


def mp3(samples, name, rate="32k"):
    return encoded(samples, name, "-b:a", rate)


def written(folder, name, value):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False, indent=1) + "\n"
    Path(HERE, folder).mkdir(exist_ok=True)
    Path(HERE, folder, name).write_text(text)
    return f"e2e/qa/cassettes/{folder}/{name}"


# The cassettes

OUT = []
WHY = "its words are those of a journey's own film; {} captures the call"


def cassette(name, call, captured, *steps, plays=None, why=None):
    out = ["[[cassette]]", f'id = "{name}"', f"call = {json.dumps(call)}", 'origin = "written"', "capture = false",
           f"why_not_captured = {json.dumps(why or WHY.format(captured))}"]
    if plays:
        out.append(f"plays = {plays}")
    for step in steps:
        out += ["", "[[cassette.step]]", *step]
    OUT.append("\n".join(out))


def step(method, host, path, answer=None, body=None, media=None, at=None, wait=None, echo=None, many=False, fails=None):
    out = [f'method = "{method}"', f'host = "{host}"', f'path = "{path}"']
    if body:
        out.append("body = { " + ", ".join(f"{json.dumps(key)} = {want}" for key, want in body.items()) + " }")
    if answer:
        out.append(f'answer = "{answer}"')
    if fails:
        out.append(f'fails = "{fails}"')
    if media:
        out.append(f'media = {{ file = "{media}"' + (f', at = "{at}"' if at else "") + " }")
    if echo:
        out.append(f"echo = {{ step = {echo[0]}, field = {json.dumps(echo[1])}, at = {json.dumps(echo[2])} }}")
    if wait:
        out.append(f"wait_ms = {wait}")
    if many:
        out.append("many = true")
    return out


PRESENT = "{ present = true }"
SAID = "e2e/qa/cassettes/answers/claude-said.json"


def holds(text):
    return "{ contains = " + json.dumps(text, ensure_ascii=False) + " }"


def claude(field, text, *also, wait=None):
    body = {f"/output_config/format/schema/properties/{field}": PRESENT}
    if also:
        body["/messages/0/content"] = holds(also[0])
    return step("POST", "api.anthropic.com", "/v1/messages", SAID, body, text, "/content/0/text", wait)


ELEVEN = "crates/ai/tests/fixtures/elevenlabs"
NIGHT = said(lines("NIGHT"), 1)
HIGHLIGHT = NIGHT[4:14]
# What goes to the provider: what the cut plays and half a second on each side.
SENT = (HIGHLIGHT[0][0][1] - 0.5, HIGHLIGHT[-1][-1][2] + 0.5)
LENGTH = SENT[1] - SENT[0]
NARRATOR = {1: 260, 2: 260}


def moved(words, by):
    return [(word, start - by, end - by, who) for word, start, end, who in words]


def voices():
    words = moved([word for line in HIGHLIGHT for word in line], SENT[0])
    changed = mp3(sound(words, LENGTH + 0.5, NARRATOR, 0.06), "night-changed.mp3")
    cleaned = mp3(sound(words, LENGTH + 0.3, {1: 170, 2: 330}, 0.04), "night-cleaned.mp3")
    # One speaker: their lines alone, with 80 ms around each and 300 between.
    host, at = [], 0.0
    for line in HIGHLIGHT:
        if line[0][3] == 1:
            host += moved(line, line[0][1] - 0.08 - at)
            at += line[-1][2] - line[0][1] + 0.16 + 0.3
    one = mp3(sound(host, at + 0.5, NARRATOR, 0.06), "night-changed-one.mp3")
    for name, kind, path, media, call in [
        ("night-changed-one", "voice-changer", "/v1/voice-changer/{voice}", one, "changes the voice of the one who asks"),
        ("night-changed", "voice-changer", "/v1/voice-changer/{voice}", changed, "changes every voice of the night shift"),
        ("night-cleaned", "isolation", "/v1/audio-isolation", cleaned, "cleans the voices of the night shift"),
    ]:
        captured = "elevenlabs-voice-change" if kind == "voice-changer" else "elevenlabs-isolation"
        cassette(name, f"ElevenLabs {call}", captured,
                 step("POST", "api.elevenlabs.io", path, f"{ELEVEN}/{kind}-audio.http", media=media))
    # The rest of a cut made longer: the line after the highlight.
    more = moved(NIGHT[14], NIGHT[14][0][1] - 0.5)
    rest = mp3(sound(more, 9, NARRATOR, 0.06), "night-changed-rest.mp3")
    cassette("night-changed-rest", "ElevenLabs changes the voice of what a longer cut adds", "elevenlabs-voice-change",
             step("POST", "api.elevenlabs.io", "/v1/voice-changer/{voice}", f"{ELEVEN}/voice-changer-audio.http", media=rest))
    # Six and a half minutes go in two parts, split where nobody speaks.
    long, at = [], 1
    while at < 400:
        one = said(lines("NIGHT")[4:14], at)
        long += [word for line in one for word in line]
        at = int(one[-1][-1][2]) + 2
    parts = [mp3(sound(moved(long, 4.5), 274.9, NARRATOR), "night-long-1.mp3", "16k"),
             mp3(sound(moved(long, 278.88), 117.1, NARRATOR), "night-long-2.mp3", "16k")]
    change = dict(answer=f"{ELEVEN}/voice-changer-audio.http")
    cassette("night-long-changed", "ElevenLabs changes a long voice in two parts, and Bardo is closed during the second",
             "elevenlabs-voice-change",
             step("POST", "api.elevenlabs.io", "/v1/voice-changer/{voice}", media=parts[0], **change),
             step("POST", "api.elevenlabs.io", "/v1/voice-changer/{voice}", media=parts[1], wait=45_000, **change),
             step("POST", "api.elevenlabs.io", "/v1/voice-changer/{voice}", media=parts[1], **change))


DUBBED = [
    "Quem estava na sala naquela noite?",
    "Dois de nós e uma cafeteira gelada.",
    "E o que vocês ouviram primeiro?",
    "Nada por uma hora. Depois um tom, mais fino que um fio de cabelo.",
    "Ele nos chamava o tempo todo, e fomos nós que paramos de ouvir.",
    "Um ano de silêncio por um ajuste errado?",
    "Um número em um arquivo. Um único dígito.",
    "Como ele soava para você?",
    "Como chuva num telhado de zinco, muito longe.",
    "Escrevemos na parede, e ainda está lá.",
]


def dubs():
    # A dub is sent what the cut plays and nothing around it.
    start_of = HIGHLIGHT[0][0][1]
    words, segments = [], []
    for nth, (text, line) in enumerate(zip(DUBBED, HIGHLIGHT)):
        start, end, who = line[0][1] - start_of, line[-1][2] - start_of, line[0][3]
        spoken = text.split()
        each = (end - start) / len(spoken)
        words += [(word, start + n * each, start + (n + 0.75) * each, who) for n, word in enumerate(spoken)]
        segments.append({"id": f"seg_{nth + 1}", "speaker_id": f"speaker_{who - 1}", "start_s": round(start, 2),
                         "end_s": round(end, 2), "source_text": " ".join(word for word, *_ in line),
                         "translation": text, "disabled": False, "disabled_reason": None})
    dub = encoded(sound(words, HIGHLIGHT[-1][-1][2] - start_of + 0.8, {1: 210, 2: 400}), "night-dub.flac")
    transcript = written("answers", "night-dub-transcript.json",
                         {"source_language": "en", "target_language": "pt-BR", "revision": 0, "segments": segments})
    project, language = "/v1/dubbing/project/dubprj_4k2n8v", "/v1/dubbing/project/dubprj_4k2n8v/language/dublng_9x1c7m"

    def ask(method, path, answer, **more):
        return step(method, "api.elevenlabs.io", path, answer if "/" in answer else f"{ELEVEN}/{answer}.http", **more)

    def look(state):
        return [ask("GET", project, "dub-project-ready"), ask("GET", language, f"dub-language-{state}")]

    order = ask("POST", "/v1/dubbing/project", "dub-ordered")
    ending = [*look("completed"), ask("GET", language, "dub-language-completed"),
              ask("GET", language + "/transcript", transcript),
              step("GET", "storage.example.com", "/dub.flac", f"{ELEVEN}/dub-sound.http", media=dub),
              ask("DELETE", project, "dub-deleted")]
    cassette("night-dub", "ElevenLabs dubs the night shift into Portuguese", "elevenlabs-dub", order, *look("processing"), *ending)
    cassette("night-dub-slow", "ElevenLabs takes a while to dub the night shift", "elevenlabs-dub",
             order, *(one for _ in range(5) for one in look("processing")), *ending)
    listed = written("answers", "night-dub-listed.json", {"projects": [json.loads(
        (ROOT / ELEVEN / "dub-ordered.http").read_text().split("\n\n", 1)[1])], "next_cursor": None})
    cassette("night-dub-lost", "ElevenLabs takes a dub whose answer never arrives, and lists it afterwards", "elevenlabs-dub",
             ask("POST", "/v1/dubbing/project", "dub-ordered", body={"/reference": PRESENT}, wait=60_000),
             ask("GET", "/v1/dubbing/project", listed, echo=(1, "/reference", "/projects/0/reference")),
             *look("processing"), *ending)
    cassette("night-dub-refused", "ElevenLabs takes a dub and finds no speech in it", "elevenlabs-dub",
             order, ask("GET", project, "dub-project-failed"), ask("DELETE", project, "dub-deleted"))


CAPTIONS = [
    "Quem estava na sala naquela noite?",
    "Dois de nós e uma cafeteira gelada.",
    "E o que vocês ouviram primeiro?",
    "Nada por uma hora.",
    "Depois um tom, mais fino que um fio de cabelo.",
    "Ele nos chamava o tempo todo, e fomos nós que paramos de ouvir.",
    "Um ano de silêncio por um ajuste errado?",
    "Um número num arquivo.",
    "Um único dígito.",
    "Como ele soava para você?",
    "Como chuva num telhado de zinco, muito longe.",
    "Escrevemos na parede, e ainda está lá.",
    "Quem estava naquela sala?",
]


def captions():
    def numbered(name, texts):
        return written("texts", f"{name}.json", {"captions": [{"number": n + 1, "text": text} for n, text in enumerate(texts)]})

    for name, call, texts, first in [
        ("night-captions", "the twelve sentences of the night shift, and its opening line when it is on", CAPTIONS, "1 Um, so who was"),
        ("night-captions-more", "the sentences a longer cut adds", [
            "Podemos ver a parede?",
            "Depois do intervalo, se você achar a luz.",
            "Então vamos andando até lá agora.",
            "Cuidado com os cabos no chão.",
            "Eles parecem mais velhos que a antena.",
            "Alguns são, e ainda funcionam.",
        ], "1 Can we see the wall"),
        ("night-captions-mended", "a sentence the user mended", ["E o que você ouviu naquela noite?"], "1 And what did you hear that night"),
        ("night-captions-opening", "the opening line alone", ["Quem estava naquela sala?"], "1 Who was in the"),
    ]:
        cassette(name, f"Claude translates {call}", "claude-text-json", claude("captions", numbered(name, texts), first))


def spoken(name, text, pitch, match, call, slow=None):
    """`text` read aloud, 60 ms a letter, with the times of its letters."""
    each, at, words = 0.06, 0.0, []
    for word in text.split(" "):
        words.append((word, at, at + len(word) * each, 1))
        at += (len(word) + 1) * each
    media = mp3(sound(words, at + 0.2, {1: pitch}), f"{name}.mp3")
    letters = {"characters": list(text),
               "character_start_times_seconds": [round(n * each, 3) for n in range(len(text))],
               "character_end_times_seconds": [round((n + 1) * each, 3) for n in range(len(text))]}
    answer = written("answers", f"{name}.json", json.dumps(
        {"audio_base64": "", "alignment": letters, "normalized_alignment": letters}, ensure_ascii=False) + "\n")

    def read(wait=None):
        return step("POST", "api.elevenlabs.io", "/v1/text-to-speech/{voice}/with-timestamps", answer,
                    {"/text": holds(match)}, media, "/audio_base64", wait)

    cassette(name, f"ElevenLabs reads {call}", "elevenlabs-speech", read())
    if slow:
        cassette(slow, f"ElevenLabs reads {call}, and Bardo is closed meanwhile", "elevenlabs-speech", read(45_000), plays=1)


OPENING = "Nobody at the dish expected an answer. Then one came."
CLOSING = "One number kept them apart for a year. What else are we not hearing?"
OPENING_PT = "Ninguém na antena esperava uma resposta. Até que uma chegou."
TYPED = "Nobody at the dish was ready for an answer."


def narrated():
    def text(name, said, sentences, view=False):
        return written("texts", f"{name}.json", {"text": said, "sentences": sentences, "view": view})

    opening = text("night-opening", OPENING, [4, 5])
    cassette("night-opening-in-portuguese", "Claude writes in Portuguese what is said before the night shift", "claude-text-json",
             claude("sentences", text("night-opening-pt", OPENING_PT, [4, 5]), "Language: Brazilian Portuguese"))
    cassette("night-opening", "Claude writes what is said before the night shift", "claude-text-json",
             claude("sentences", opening, "before the clip starts"))
    cassette("night-opening-slow", "Claude writes what is said before the night shift, and Bardo is closed meanwhile",
             "claude-text-json", claude("sentences", opening, "before the clip starts", wait=45_000), plays=1)
    cassette("night-closing", "Claude writes what is said after the night shift", "claude-text-json",
             claude("sentences", text("night-closing", CLOSING, [8], True), "once the clip is over"))
    spoken("night-opening-read", OPENING, 240, "expected an answer", "what is said before the night shift", "night-opening-read-slow")
    spoken("night-opening-typed", TYPED, 240, "was ready for an answer", "the opening as the user wrote it again")
    spoken("night-closing-read", CLOSING, 240, "What else are we not hearing", "what is said after the night shift")
    spoken("night-opening-pt-read", OPENING_PT, 240, "esperava uma resposta", "what is said in Portuguese before the night shift")


def posts():
    def of(name, title, text, tags):
        return written("texts", f"{name}.json", {"posts": [
            {"network": network, "title": title if network == "youtube" else "", "other_titles": [], "description": text,
             "tags": tags, "item_end": True} for network in ("youtube", "tiktok", "instagram_reels", "x")]})

    cassette("night-posts-in-portuguese", "Claude writes the posts of the night shift in Portuguese", "claude-text-json",
             claude("posts", of("night-posts-pt", "A noite em que a antena ouviu de novo",
                                "Um ano de silêncio por causa de um número num arquivo.", ["espaço", "rádio"]),
                    "written in Portuguese"))
    cassette("night-posts", "Claude writes the posts of the night shift, with a word the user may cover and an address that holds it",
             "claude-text-json",
             claude("posts", of("night-posts", "Damn cold coffee and one tone from space",
                                "One damned number kept the dish deaf for a year. Damn. The whole talk: https://example.com/damn-dish",
                                ["space", "radio"])))
    cassette("night-channel-read", "YouTube reads the channel of an account already connected", None,
             step("GET", "www.googleapis.com", "/youtube/v3/channels", "crates/publish/tests/fixtures/google-oauth/channels-mine.http"),
             why="a network: the capture run signs in to nobody's account")
    cassette("night-track-slow", "ElevenLabs composes a soundtrack, slowly enough to look at the form meanwhile", "elevenlabs-music",
             step("POST", "api.elevenlabs.io", "/v1/music", "crates/ai/tests/fixtures/elevenlabs/music-track.http",
                  {"/prompt": PRESENT}, "e2e/qa/cassettes/media/music-30s.mp3", wait=12_000))
    sings = written("answers", "lyria-sings.json", json.dumps({
        "id": "v1_SingsForAJourney", "status": "completed", "model": "lyria-4", "object": "interaction",
        "steps": [{"type": "user_input", "content": [{"type": "text", "text": "Slow radio hum"}]},
                  {"type": "model_output", "content": [
                      {"type": "text", "text": json.dumps({"title": "Night hum", "vocals": True})},
                      {"type": "audio", "mime_type": "audio/mpeg", "data": ""}]}],
        "usage": {"total_input_tokens": 20, "input_tokens_by_modality": [{"modality": "text", "tokens": 20}],
                  "total_output_tokens": 0, "total_tokens": 20}}, indent=1))
    cassette("night-track-sings", "Lyria composes a soundtrack that may sing", "lyria-track",
             step("POST", "generativelanguage.googleapis.com", "/v1beta/interactions", sings,
                  {"/model": '"lyria-{version}"'}, "e2e/qa/cassettes/media/music-30s.mp3", "/steps/1/content/1/data"))


if __name__ == "__main__":
    written("answers", "claude-said.json", json.dumps({
        "id": "msg_01SaidForAJourney00000", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
        "content": [{"type": "text", "text": ""}], "stop_reason": "end_turn", "stop_sequence": None,
        "usage": {"input_tokens": 5200, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 1400}}, indent=1))
    voices()
    dubs()
    captions()
    narrated()
    posts()
    head = "# What the providers answer about the film of the journeys `highlight-edit*` and\n# `highlight-render*`. Written by answers/night_shift.py: change it there.\n\n"
    Path(HERE, "highlight-edit.toml").write_text(head + "\n\n".join(OUT) + "\n")
