"""Draws the figures of a pose sheet and writes the cassettes that answer with them.

    python3 e2e/qa/cassettes/answers/figures.py

A figure is 864 x 1152 on a clear ground, as Nano Banana 3 answers. A mouth is
its pose again with another mouth and nothing else, because Bardo finds the
mouth by comparing the two. Needs Pillow.
"""

from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent.parent
SKIN, INK = (222, 170, 140, 255), (52, 40, 40, 255)
COATS = {"": ((38, 92, 110, 255), (70, 44, 32, 255)), "-again": ((122, 52, 74, 255), (70, 44, 32, 255))}
# What the request of each pose says and no other does.
POSES = {
    "rest": "Standing relaxed with both arms at the sides",
    "explain": "Explaining something",
    "point": "Pointing with the left arm",
    "think": "Thinking: one hand on the chin",
    "surprise": "Surprised: both hands raised",
    "doubt": "Doubtful: arms crossed",
    "own": "Holding a lantern up",
}
MOUTHS = {"small": "the mouth a little open", "wide": "the mouth wide open"}
# The elbow and the hand of each arm, from the shoulders at (300, 470) and (564, 470).
ARMS = {
    "rest": (((262, 640), (280, 800)), ((602, 640), (584, 800))),
    "explain": (((220, 610), (150, 500)), ((602, 640), (584, 800))),
    "point": (((262, 640), (280, 800)), ((700, 450), (826, 430))),
    "think": (((262, 640), (280, 800)), ((640, 610), (500, 420))),
    "surprise": (((200, 560), (170, 380)), ((664, 560), (694, 380))),
    "doubt": (((250, 620), (520, 610)), ((614, 620), (344, 650))),
    "own": (((262, 640), (280, 800)), ((680, 520), (700, 330))),
}


def figure(pose, mouth=None, coat=""):
    jacket, hair = COATS[coat]
    image = Image.new("RGBA", (864, 1152), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((322, 760, 424, 1130), 30, (44, 48, 60, 255))
    draw.rounded_rectangle((440, 760, 542, 1130), 30, (44, 48, 60, 255))
    draw.rounded_rectangle((286, 420, 578, 820), 90, jacket)
    draw.rectangle((398, 360, 466, 440), SKIN)
    draw.ellipse((306, 90, 558, 350), hair)
    draw.ellipse((326, 130, 538, 390), SKIN)
    draw.pieslice((318, 92, 546, 300), 180, 360, hair)
    look = 12 if pose == "think" else 0
    for x in (384, 480):
        draw.ellipse((x - 36, 222, x + 36, 294), outline=INK, width=7)
        draw.ellipse((x - 9 + look, 249 - look, x + 9 + look, 267 - look), INK)
    draw.line((420, 256, 444, 256), INK, 7)
    if mouth == "small":
        draw.ellipse((408, 320, 456, 344), (96, 28, 34, 255))
    elif mouth == "wide":
        draw.ellipse((400, 310, 464, 364), (96, 28, 34, 255))
    else:
        draw.arc((396, 300, 468, 344), 30, 150, (140, 50, 54, 255), 8)
    for shoulder, (elbow, hand) in zip(((318, 470), (546, 470)), ARMS[pose]):
        draw.line((shoulder, elbow, hand), jacket, 62, "curve")
        for x, y in (shoulder, elbow):
            draw.ellipse((x - 31, y - 31, x + 31, y + 31), jacket)
        draw.ellipse((hand[0] - 36, hand[1] - 36, hand[0] + 36, hand[1] + 36), SKIN)
    if pose == "own":
        draw.rounded_rectangle((664, 190, 736, 300), 14, (240, 190, 70, 255), INK, 8)
    return image


def cassette(name, call, text, wait=0):
    return f'''
[[cassette]]
id = "{name}"
call = "{call}"
origin = "written"
capture = false
why_not_captured = "the pictures of a journey: the call itself is captured as gemini-figure"

[[cassette.step]]
method = "POST"
host = "generativelanguage.googleapis.com"
path = "/v1beta/interactions"
body = {{ "/model" = "gemini-nano-banana-3", "/response_format/type" = "image", "/input" = {{ contains = "{text}" }} }}
answer = "crates/ai/tests/fixtures/gemini-figures/drawn.http"
media = {{ file = "e2e/qa/cassettes/media/{name.removesuffix("-slow")}.png", at = "/steps/1/content/0/data" }}
''' + (f"wait_ms = {wait}\n" if wait else "")


def sunburst(name, call, text, first=False):
    """The same picture from OpenAI: a first pose is a generation, all else an edit."""
    sent = '"/images" = { present = false }' if first else '"/images" = { present = true }'
    picture = name.replace("sunburst", "figure")
    return f'''
[[cassette]]
id = "{name}"
call = "{call}"
origin = "written"
capture = false
why_not_captured = "the pictures of a journey: the calls themselves are captured as openai-figure and openai-figure-from"

[[cassette.step]]
method = "POST"
host = "api.openai.com"
path = "/v1/images/{"generations" if first else "edits"}"
body = {{ "/model" = "gpt-image-2.6-sunburst", "/background" = "transparent", "/prompt" = {{ contains = "{text}" }}, {sent} }}
answer = "crates/ai/tests/fixtures/openai/images-figure{"" if first else "-edited"}.http"
media = {{ file = "e2e/qa/cassettes/media/{picture}.png", at = "/data/0/b64_json" }}
'''


def refused(name, text, answer):
    """A figure that never comes: what the provider says, or nothing at all."""
    plain = cassette(name, f"Gemini figure: {text}, {'refused' if answer else 'no answer'}", text)
    plain = plain[: plain.index("answer = ")]
    return plain + (f'answer = "{answer}"\n' if answer else 'fails = "unanswered"\n')


def main():
    portrait = Image.new("RGBA", (480, 720), (226, 214, 190, 255))
    portrait.alpha_composite(figure("rest").crop((192, 40, 672, 760)))
    portrait.convert("RGB").save(HERE / "media" / "figure-portrait.png", optimize=True)
    written = ["# The figures of a pose sheet. Written by answers/figures.py: change that, not this.\n"]
    for pose, text in POSES.items():
        for coat in COATS:
            name = f"figure-{pose}{coat}"
            figure(pose, None, coat).save(HERE / "media" / f"{name}.png", optimize=True)
            written.append(cassette(name, f"Gemini figure: {pose}{', drawn again' if coat else ''}", text))
            for mouth, says in MOUTHS.items():
                if pose in ("rest", "explain", "point"):
                    figure(pose, mouth, coat).save(HERE / "media" / f"{name}-{mouth}.png", optimize=True)
                    written.append(cassette(f"{name}-{mouth}", f"Gemini figure: {pose}{coat}, mouth {mouth}", says))
        written.append(cassette(f"figure-{pose}-slow", f"Gemini figure: {pose}, taking its time", text, 20_000))
    written.append(refused("figure-point-refused", POSES["point"], "crates/ai/tests/fixtures/gemini-figures/refused.http"))
    written.append(refused("figure-think-lost", POSES["think"], None))
    for pose in ("rest", "explain", "point", "think"):
        written.append(sunburst(f"sunburst-{pose}", f"OpenAI figure: {pose}", POSES[pose], pose == "rest"))
        for mouth, says in MOUTHS.items():
            if pose != "think":
                written.append(sunburst(f"sunburst-{pose}-{mouth}", f"OpenAI figure: {pose}, mouth {mouth}", says))
    (HERE / "figures.toml").write_text("".join(written))


if __name__ == "__main__":
    main()
