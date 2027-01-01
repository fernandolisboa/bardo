#!/usr/bin/env python3
"""Writes the numbers the journeys of Ideas, Research and Performance meet
(#534): `numbers/*.http` and `../numbers.toml`.

    python3 e2e/qa/cassettes/answers/numbers.py

They fit the showcase: its channel, its four posts and its niches.
"""

import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
NETWORK = "a network: the capture run signs in to nobody's account and posts nothing"
OWN = "the numbers of a journey: the call itself is captured once"
ASPECTS = ("hook", "fit", "trend", "competition", "performance")
LEGEND = ["Far below", "Below", "About as usual", "Above", "Far above"]

out = []


def answer(name, body, status="200"):
    path = HERE / "numbers" / f"{name}.http"
    path.parent.mkdir(exist_ok=True)
    head = f"HTTP/2 {status}\ncontent-type: application/json; charset=utf-8\n\n"
    path.write_text(head + json.dumps(body, ensure_ascii=False, indent=1) + "\n", newline="\n")
    return f"e2e/qa/cassettes/answers/numbers/{name}.http"


def cassette(name, call, why, *steps):
    lines = [f'[[cassette]]\nid = "{name}"\ncall = "{call}"\norigin = "written"\ncapture = false\nwhy_not_captured = "{why}"\n']
    for step in steps:
        lines.append("[[cassette.step]]\n" + "".join(f"{key} = {value}\n" for key, value in step))
    out.append("\n".join(lines))


def step(method, host, path, file, **fields):
    return [("method", json.dumps(method)), ("host", json.dumps(host)), ("path", json.dumps(path)), *fields.items(), ("answer", json.dumps(file))]


# The decision engine's ranking of the ideas a request holds, ten at most.


def score(level, confidence):
    low = int(level)
    share = round(level - low, 2)
    odds = {str(n): 0.0 for n in range(5)}
    odds[str(low)] = round(1 - share, 2)
    if share:
        odds[str(low + 1)] = share
    return {"type": "score", "score": level, "legend": {str(n): text for n, text in enumerate(LEGEND)}, "probabilities": odds,
            "confidence": confidence}


def ranking(name, call, levels, hook="{ present = true }", wait=0):
    body = {"model": "jev-1.16.0", "usage": {"input_tokens": 2900, "output_tokens": 400}, "answers": {
        f"t{at}_{aspect}": score(levels[aspect][at % 10], round(0.62 + (at * 7 + len(aspect)) % 30 / 100, 2))
        for at in range(10) for aspect in ASPECTS}}
    one = step("POST", "api.typesafe.ai", "/v1/systemone", answer(name, body),
               body='{ "/questions/t0_fit" = { present = true }, "/questions/t2_hook" = ' + hook + " }")
    if wait:
        one.append(("wait_ms", str(wait)))
    cassette(name, call, OWN, one)


LEVELS = {
    "hook": [3.6, 3.1, 3.8, 2.9, 2.4, 3.3, 2.0, 3.7, 2.7, 3.0],
    "fit": [3.2, 2.6, 3.4, 2.8, 2.9, 3.0, 2.5, 3.9, 2.2, 3.6],
    "trend": [2.4, 2.9, 2.1, 3.0, 2.6, 2.2, 1.8, 2.7, 1.9, 2.5],
    "competition": [1.2, 2.0, 2.6, 3.1, 1.5, 2.3, 0.8, 1.9, 0.6, 1.4],
    "performance": [3.1, 1.2, 2.2, 1.6, 2.0, 2.7, 1.9, 3.5, 1.4, 2.9],
}
ranking("jev-ideas", "JEV ranking of ten ideas, each with its first line", LEVELS)
ranking("jev-ideas-one-mute", "JEV ranking of ten ideas, the third with no first line", LEVELS, "{ present = false }")
ranking("jev-ideas-few", "JEV ranking of one or two ideas", LEVELS, "{ present = false }")
ranking("jev-ideas-slow", "JEV ranking of ten ideas, slowly enough to be looked at", LEVELS, wait=8_000)

(HERE.parent / "numbers.toml").write_text(
    "# What the decision engine and the networks answer about the ideas, the niches\n# and the posts of the showcase. Written by `answers/numbers.py`: change it there.\n\n"
    + "\n".join(out), newline="\n")
