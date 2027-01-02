#!/usr/bin/env python3
"""Writes the recordings of `../ahead.toml` and `ahead/*.http`: more of what a video that runs ahead is given.

    python3 e2e/qa/cassettes/answers/ahead.py

The video is that of `runs.py`, and so is the way an answer is written down.
It needs `espeak-ng` and `ffmpeg`.
"""

import copy
import json

import texts
from runs import HERE, KICK, PLAN, REELS, SCHEMA, SCRIPT, TIKTOK, WHY, X, YOUTUBE, claude, post, scene, sentences, voice

OUT = HERE / "ahead"

CAST = copy.deepcopy(PLAN)
CAST["cast"] = [
    {"name": "The cosmonaut", "description": "A man of 27 with short dark hair, a straight brow and a white short-sleeved shirt", "item_end": True},
    {"name": "The patrolman", "description": "A man of about 50 in a long grey coat and a peaked cap, with a grey moustache", "item_end": True},
]
for number, cast in ((0, [0]), (2, [0]), (3, [0, 1]), (4, [0])):
    CAST["scenes"][number]["cast"] = cast

LONG = (
    "He wanted to be the first man in space. He had the grades. He had the nerve. He had the smile for the cameras. In 1960 they "
    "were twenty pilots. Six were picked to fly first. Grigori Nelyubov was one of them. They trained by the Black Sea. They swam. "
    "They ran. They laughed at the food. One afternoon a photographer came. They sat on the steps of a villa. The sun was in their "
    "eyes. Nelyubov stood at the back. He was still smiling. Gagarin flew in April. Titov flew in August. Nelyubov waited. He would "
    "be the third. Then he would be the fourth. Winter came. One night three of them went out without leave. At the station they "
    "drank a beer. A patrol stopped them. There was a shout. There was a shove. The officer offered them a way out. They only had "
    "to apologize. Two of them did. Nelyubov did not. By the morning he was no cosmonaut. They sent him to the far east. He flew old "
    "planes over the snow. He told people who he was. Nobody believed him. In 1966 he walked along a railway line. A few years later "
    "the photograph was printed again. Where he had stood there was a wall. But somebody had kept the first print."
)
THINGS = ["A night sky over a launch pad", "A row of pilots at attention", "A flight helmet under a lamp", "A villa by a calm sea", "Lockers with the doors open",
          "A rocket on its stand at dawn", "An empty chair in a briefing room", "A snowy platform with two lamps", "A patrolman's gloves on a table", "A biplane over a white field"]


def forty():
    """A scene for every sentence, forty of them, with the two characters here and there."""
    said = sentences(LONG)
    assert len(said) == 40, len(said)
    scenes = [scene(n, f"{THINGS[n % len(THINGS)]}, number {n + 1} of the album, 1961") for n in range(40)]
    for n in range(0, 40, 4):
        scenes[n]["cast"] = [0]
    scenes[24]["cast"] = [0, 1]
    return {**CAST, "scenes": scenes}


PLANS = [("run-plan-cast", "Claude scene plan of the cosmonaut's narration, with two characters", CAST),
         ("run-plan-forty", "Claude scene plan of the cosmonaut's longer narration, forty scenes with two characters", forty())]


# A template of an older release asks for one title.
ONE_TITLE = {name: value for name, value in YOUTUBE.items() if name != "other_titles"}

# An ad and a highlight have one title, and nobody is asked to order any.
AD_POSTS = {"posts": [
    post("youtube", "The lamp that makes your desk a set", "Three light colors, one USB-C cable. Get yours at the link: https://example.com/orbit-lamp", ["desk lamp", "lighting", "desk setup"]),
    post("tiktok", "", "Your desk, lit like a set. Get yours at the link.", ["desksetup", "lighting"]),
    post("instagram_reels", "", "Three light colors on one small lamp. Get yours at the link.", ["desksetup", "lighting"]),
    post("x", "", "Three light colors, one USB-C cable. https://example.com/orbit-lamp", ["desksetup"]),
]}
AD_STATEMENTS = {"statements": [
    {"sentence": 2, "says": "three light colors", "claim": 1},
    {"sentence": 2, "says": "powered by USB-C", "claim": 2},
]}
HIGHLIGHT_POSTS = {"posts": [
    post("youtube", "The second the whole room stood up", "A speaker tells what happened in the room when the signal came back.", ["space history", "mission control"]),
    post("tiktok", "", "And then everybody in the room stood up.", ["space", "history"]),
    post("instagram_reels", "", "What the room did when the signal came back.", ["space", "history"]),
    post("x", "", "And everybody in the room stood up.", ["space"]),
]}

# The cosmonaut's script by each writer, checked by each checker against the two entries the journeys give its dossier:
# the photograph, and the year he died.
STATEMENTS = {"statements": [
    {"sentence": 1, "says": "the cosmonauts posed by the Black Sea in 1961", "framed": "true", "entry": 1},
    {"sentence": 9, "says": "Nelyubov died in 1966", "framed": "true", "entry": 2},
]}
CALLS = {
    "claude": ("Claude", "api.anthropic.com", "/v1/messages", '"/model" = "claude-opus-{version}", ', "/system", SCHEMA),
    "openai": ("OpenAI", "api.openai.com", "/v1/responses", '"/model" = "gpt-6.{version}", ', "/instructions", "/text/format/schema/properties"),
    "gemini": ("Gemini", "generativelanguage.googleapis.com", "/v1beta/models/{gemini-4-neon|gemini-4-carbon|gemini-helium}:streamGenerateContent", "",
               "/systemInstruction/parts/0/text", "/generationConfig/responseJsonSchema/properties"),
}


def writers(out):
    for who, (name, host, path, model, system, schema) in CALLS.items():
        for what, call, says, wants, text in (
            ("script", "script of the cosmonaut's video", "You write narration scripts", "", SCRIPT),
            ("dossier-check", "dossier check of the cosmonaut's script", "You check the narration of a video against its dossier",
             f', "{schema}/statements" = {{ present = true }}', json.dumps(STATEMENTS, ensure_ascii=False)),
        ):
            id = f"cosmonaut-{what}-{who}"
            (OUT / f"{id}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + getattr(texts, who)(id, text), newline="\n")
            out.append(f"""[[cassette]]
id = "{id}"
call = "{name} {call}"
{WHY}
[[cassette.step]]
method = "POST"
host = "{host}"
path = "{path}"
body = {{ {model}"{system}" = {{ contains = "{says}" }}{wants} }}
answer = "e2e/qa/cassettes/answers/ahead/{id}.http"
""")


def helium(out):
    """The same script by the model at half the price, which answers with its own name."""
    id = "cosmonaut-script-helium"
    (OUT / f"{id}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n"
                                    + texts.gemini(id, SCRIPT).replace("gemini-4-neon", "gemini-helium"), newline="\n")
    out.append(f"""[[cassette]]
id = "{id}"
call = "Gemini Helium script of the cosmonaut's video"
{WHY}
[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/models/gemini-helium:streamGenerateContent"
body = {{ "/systemInstruction/parts/0/text" = {{ contains = "You write narration scripts" }} }}
answer = "e2e/qa/cassettes/answers/ahead/{id}.http"
""")


REFUSED = """[[cassette]]
id = "elevenlabs-music-not-allowed"
call = "ElevenLabs music refused for a key with no music permission"
origin = "written"
capture = false
why_not_captured = "a failure: a live call cannot be made to fail this way"

[[cassette.step]]
method = "POST"
host = "api.elevenlabs.io"
path = "/v1/music"
answer = "crates/ai/tests/fixtures/elevenlabs/music-missing-permission.http"

[[cassette]]
id = "gemini-thumbnail-filtered"
call = "Gemini picture of a thumbnail's background, filtered out by the provider"
origin = "written"
capture = false
why_not_captured = "a failure: a live call cannot be made to fail this way"

[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/models/gemini-nano-banana-3:generateContent"
body = { "/contents/0/parts/0/text" = { contains = "A panel of small mirrors on grey lunar dust" } }
answer = "crates/ai/tests/fixtures/gemini/generate-image-safety.http"

[[cassette]]
id = "reels-room-slow"
call = "Instagram's room today, read before a run ahead posts, whose answer takes its time"
origin = "written"
capture = false
why_not_captured = "a network: the capture run signs in to nobody's account and posts nothing"

[[cassette.step]]
method = "GET"
host = "graph.facebook.com"
path = "/v25.0/{user}/content_publishing_limit"
answer = "crates/publish/tests/fixtures/instagram-upload/limit-room.http"
wait_ms = 60000

[[cassette]]
id = "tiktok-start-slow"
call = "TikTok upload to the inbox, whose start is answered late"
origin = "written"
capture = false
why_not_captured = "a network: the capture run signs in to nobody's account and posts nothing"

[[cassette.step]]
method = "POST"
host = "open.tiktokapis.com"
path = "/v2/post/publish/inbox/video/init/"
answer = "crates/publish/tests/fixtures/tiktok-upload/init-ok.http"
wait_ms = 60000
"""


# What Ask Bardo says where a journey follows, and how its recording is told.
ASKED = [
    ("ask-declared-import", "points at a button of the dossier",
     {"kind": "answer", "reply": "Declare it on the video's dossier, with the basis that lets you use it.",
      "steps": [{"text": "Press **Add a declared import** and pick the picture.", "place": "videos/dossier", "anchor": "dossier-declare"}],
      "sources": ["dossier#declared-imports"], "look": []}),
    ("ask-highlight-next", "says what is left to do in a highlight",
     {"kind": "answer", "reply": "The highlight is cut, so what is left is to render it and then to publish it. You can adjust the cut first.",
      "steps": [{"text": "To change the cut, its captions or its sound, open **Edit**.", "place": "videos/edit", "anchor": ""},
                {"text": "On **Render**, review the video and render it.", "place": "videos/render", "anchor": "render-checks"},
                {"text": "On **Publish**, write the posts and schedule or export them.", "place": "videos/publish", "anchor": "publish-video"}],
      "sources": ["highlight#cut", "highlight#posts", "render#render"], "look": []}),
]


def asked(out):
    for id, what, says in ASKED:
        (OUT / f"{id}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude(id, json.dumps(says)), newline="\n")
        out.append(f"""[[cassette]]
id = "{id}"
call = "Claude text on the quick model, which {what}"
origin = "written"
capture = false
why_not_captured = "an answer to a question is not the same twice: this one points where a journey follows"

[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = {{ "/model" = "claude-haiku-{{version}}" }}
answer = "e2e/qa/cassettes/answers/ahead/{id}.http"
""")


def main():
    OUT.mkdir(exist_ok=True)
    out = ["# More of what a video that runs ahead is given.\n# Written by `answers/ahead.py`: change it there.\n"]
    for name, call, says in PLANS:
        text = json.dumps(says, ensure_ascii=False)
        (OUT / f"{name}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude(name, text), newline="\n")
        out.append(f"""[[cassette]]
id = "{name}"
call = "{call}"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = {{ "/model" = "claude-opus-{{version}}", "/system" = {{ contains = "You plan the visuals of a faceless YouTube video" }}, "{SCHEMA}/scenes" = {{ present = true }} }}
answer = "e2e/qa/cassettes/answers/ahead/{name}.http"
""")
    (OUT / "run-script-long.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude("run-script-long", LONG), newline="\n")
    out.append(f"""[[cassette]]
id = "run-script-long"
call = "Claude script of the cosmonaut's video, forty short sentences"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = {{ "/model" = "claude-opus-{{version}}", "/system" = {{ contains = "You write narration scripts" }} }}
answer = "e2e/qa/cassettes/answers/ahead/run-script-long.http"
""")
    spoken = json.dumps(voice(LONG, "voice-cosmonaut-long.mp3"), ensure_ascii=False, separators=(",", ":"))
    (OUT / "run-voice-long.http").write_text(f"HTTP/2 200\ncontent-type: application/json; charset=utf-8\ncharacter-cost: {len(LONG)}\n\n{spoken}\n", newline="\n")
    out.append(f"""[[cassette]]
id = "run-voice-long"
call = "ElevenLabs narration with its timings, of the script run-script-long answers"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.elevenlabs.io"
path = "/v1/text-to-speech/{{voice}}/with-timestamps"
body = {{ "/text" = {{ contains = "first man in space" }} }}
answer = "e2e/qa/cassettes/answers/ahead/run-voice-long.http"
media = {{ file = "e2e/qa/cassettes/media/voice-cosmonaut-long.mp3", at = "/audio_base64" }}
""")
    posts = json.dumps({"posts": [ONE_TITLE, TIKTOK, REELS, X, KICK]}, ensure_ascii=False)
    (OUT / "posts-one-title.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude("posts-one-title", posts), newline="\n")
    out.append(f"""[[cassette]]
id = "posts-one-title"
call = "Claude post texts with one title for YouTube, as a template of an older release asks for"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = {{ "/model" = "claude-opus-{{version}}", "{SCHEMA}/posts" = {{ present = true }}, "{SCHEMA}/ad" = {{ present = false }} }}
answer = "e2e/qa/cassettes/answers/ahead/posts-one-title.http"
""")
    for name, call, system, wants, answer in (
        ("posts-ad", "Claude post texts of an ad", "You write the post text of a short video ad", "posts", AD_POSTS),
        ("posts-ad-check", "Claude claims check of an ad's post texts", "You check the post texts of a video ad", "statements", AD_STATEMENTS),
        ("posts-highlight", "Claude post texts of a highlight", "You write the post text of a short video cut from a longer one", "posts", HIGHLIGHT_POSTS),
    ):
        body = json.dumps(answer, ensure_ascii=False)
        (OUT / f"{name}.http").write_text("HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n" + claude(name, body), newline="\n")
        out.append(f"""[[cassette]]
id = "{name}"
call = "{call}"
{WHY}
[[cassette.step]]
method = "POST"
host = "api.anthropic.com"
path = "/v1/messages"
body = {{ "/model" = "claude-opus-{{version}}", "/system" = {{ contains = "{system}" }}, "{SCHEMA}/{wants}" = {{ present = true }} }}
answer = "e2e/qa/cassettes/answers/ahead/{name}.http"
""")
    writers(out)
    helium(out)
    asked(out)
    out.append(REFUSED)
    (HERE.parent / "ahead.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
