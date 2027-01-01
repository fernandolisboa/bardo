#!/usr/bin/env python3
"""Writes what the networks answer a batch of posts: `batch/*.http` and `../batch.toml`.

    python3 e2e/qa/cassettes/answers/batch.py

Each post of a batch is a recording of its network's file with ids of its own,
because Bardo keeps one publication for each post. A YouTube video is told by
the time it asks to be made public at.
"""

import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT, OUT = HERE.parents[3], HERE / "batch"
TIMES = [
    "2028-03-11T09:00:00Z", "2028-03-11T13:00:00Z", "2028-03-11T18:00:00Z",
    "2028-03-12T09:00:00Z", "2028-03-12T13:00:00Z", "2028-03-12T18:00:00Z",
    # Six in the evening of New York on three days, the clocks going forward in the second.
    "2028-03-11T23:00:00Z", "2028-03-12T22:00:00Z", "2028-03-13T22:00:00Z",
    # A day written the same in English and in Portuguese.
    "2028-04-04T09:00:00Z",
]


def recording(network, name):
    return next(one for one in tomllib.loads((HERE.parent / f"{network}.toml").read_text())["cassette"] if one["id"] == name)


def toml(value):
    if isinstance(value, dict):
        return "{ " + ", ".join(f'"{key}" = {toml(one)}' for key, one in value.items()) + " }"
    return str(value).lower() if isinstance(value, bool) else '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def own(name, call, steps, ids):
    """A recording whose answers, and the paths and queries that carry them back, have ids of their own."""
    def put(text):
        for old, new in ids.items():
            text = text.replace(old, new)
        return text
    out = [f'[[cassette]]\nid = "{name}"\ncall = "{call}"\norigin = "written"\ncapture = false\n'
           'why_not_captured = "a network: the capture run signs in to nobody\'s account and posts nothing"\n']
    for step in steps:
        said = (ROOT / step["answer"]).read_text()
        answer = step["answer"]
        if put(said) != said:
            file = OUT / f"{name}-{Path(answer).name}"
            file.write_text(put(said), newline="\n")
            answer = str(file.relative_to(ROOT))
        lines = [f"{key} = {toml(step[key])}" for key in ("method", "host", "path", "query", "body") if key in step]
        out.append("[[cassette.step]]\n" + "\n".join(lines) + f'\nanswer = "{answer}"\n')
    return "\n".join(out)


def youtube(number, at):
    video, session = f"Batch{number:06}", f"FIXTURE-batch-{number}"
    start, send, _, _ = recording("youtube", "youtube-upload")["step"]
    start = {**start, "body": {"/status/privacyStatus": "private", "/status/publishAt": at}}
    send = {**send, "query": {"upload_id": session}}
    read = {"method": "GET", "host": "www.googleapis.com", "path": "/youtube/v3/videos", "query": {"part": "snippet,status", "id": video},
            "answer": "crates/publish/tests/fixtures/youtube-upload/videos-scheduled.http"}
    ids = {"Xb7kQ2mN9pA": video, "FIXTURE-upload-id-1": session, "2026-10-04T22:00:00.000Z": at}
    day = at[5:13].replace("T", "-")
    live = {**read, "answer": "crates/publish/tests/fixtures/youtube-upload/videos-processed-public.http"}
    return [own(f"batch-youtube-{day}", f"YouTube upload of a batch, made public at {at}", [start, send, read], ids),
            own(f"batch-youtube-{day}-live", f"The YouTube video of {at} read again, public", [live], ids)]


def reel(number):
    steps = recording("instagram", "instagram-upload-scheduled")["step"]
    container, media = f"178956956680{number:05}", f"179202384220{number:05}"
    steps = [{**step, "path": step["path"].replace("{container}", container).replace("{media}", media)} for step in steps]
    return own(f"batch-reel-{number}", f"Instagram Reel {number} of a batch, published at its time", steps,
               {"17895695668004550": container, "17920238422030506": media, "C1aBcDeFgHi": f"C1aBatch{number:03}"})


def tweet(number):
    file, sent = f"18800281060205{number:05}", f"18800281060206{number:05}"
    steps = []
    for step in recording("x", "x-upload")["step"]:
        step = {**step, "path": step["path"].replace("{media}", file)}
        if step["path"] == "/2/media/upload":
            step["query"] = {**step["query"], "media_id": file}
        if step["path"] == "/2/tweets":
            step["body"] = {"/media/media_ids/0": file}
        steps.append(step)
    return own(f"batch-tweet-{number}", f"X post {number} of a batch", steps, {"1880028106020515840": file, "1880028106020515999": sent})


def main():
    OUT.mkdir(exist_ok=True)
    for old in OUT.glob("*.http"):
        old.unlink()
    out = ["# What the networks answer a batch of highlights (#712), each post with ids of its own. Written by answers/batch.py.\n"]
    for number, at in enumerate(TIMES, 1):
        out += youtube(number, at)
    out += [reel(number) for number in range(1, 6)] + [tweet(number) for number in range(1, 7)]
    (HERE.parent / "batch.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
