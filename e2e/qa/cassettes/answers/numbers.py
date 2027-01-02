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

# The posts of Space Archives. YouTube's are the showcase's four and the
# Short and the regular video a journey links; the other networks' are the ones
# `performance` journeys start from.

PUBLISH = "crates/publish/tests/fixtures"
POSTS = {
    "e2eArchive0": ("2026-11-22T14:00:00Z", {"viewCount": "9120", "likeCount": "611", "commentCount": "48"}),
    "e2eArchive1": ("2026-12-07T14:00:00Z", {"viewCount": "2204", "commentCount": "9"}),
    "e2eArchive2": ("2026-12-17T14:00:00Z", {"viewCount": "13950", "likeCount": "1204", "commentCount": "131"}),
    # No date, so that its post keeps the one its journey gives it.
    "e2eArchive3": (None, {"viewCount": "2890", "likeCount": "188"}),
    "e2eArchive4": ("2026-11-30T14:00:00Z", {"viewCount": "31400", "likeCount": "2050", "commentCount": "164"}),
    "e2eProbe001": ("2026-12-10T14:00:00Z", {"viewCount": "48210", "likeCount": "3120", "commentCount": "207"}),
}


def public(name, call, without=()):
    items = [{"id": one, **({"snippet": {"publishedAt": at}} if at else {}), "statistics": numbers} for one, (at, numbers) in POSTS.items() if one not in without]
    cassette(name, call, OWN, step("GET", "www.googleapis.com", "/youtube/v3/videos", answer(name, {"items": items}),
                                   query='{ part = "statistics,snippet" }'))


public("youtube-posts", "YouTube public numbers of the showcase's posts: one hides its likes, one its comments")
public("youtube-posts-one-gone", "YouTube public numbers of the showcase's posts, one of them made private", ["e2eArchive2"])

MARKET = "crates/ai/tests/fixtures/market-data"


def market(name, told, duration, search, wait=None):
    """One niche: the search of one length, then the videos' and the channels' numbers."""
    host, steps = "www.googleapis.com", []
    steps.append(step("GET", host, "/youtube/v3/search", f"{MARKET}/{search}.http", query=f'{{ type = "video", videoDuration = "{duration}" }}'))
    if wait:
        steps[0].append(("wait_ms", str(wait)))
    steps.append(step("GET", host, "/youtube/v3/videos", f"{MARKET}/videos-space-history.http"))
    steps.append(step("GET", host, "/youtube/v3/channels", f"{MARKET}/channels-space-history.http"))
    cassette(name, f"YouTube market data of a niche, {told}", OWN, *steps)


market("youtube-market-short", "videos under 4 minutes", "short", "search-space-history-short")
market("youtube-market-long", "videos of 4 to 20 minutes", "medium", "search-space-history-medium")

cassette("youtube-own-channel", "YouTube tells whose channel an account is", NETWORK, step(
    "GET", "www.googleapis.com", "/youtube/v3/channels", f"{PUBLISH}/google-oauth/channels-mine.http", query='{ mine = "true" }'))

cassette("youtube-same-channel", "YouTube answers a check of the account: the channel that signed in", NETWORK, step(
    "GET", "www.googleapis.com", "/youtube/v3/channels",
    answer("youtube-same-channel", {"items": [{"id": "UCx9Fixture-Channel-Id01", "snippet": {"title": "Arquivos do Espaço"}}]}), query='{ mine = "true" }'))

cassette("youtube-money-refused", "YouTube Analytics refuses the money metrics: a channel outside the Partner Program", NETWORK, step(
    "GET", "youtubeanalytics.googleapis.com", "/v2/reports", f"{PUBLISH}/youtube-analytics/money-forbidden.http", query='{ metrics = { contains = "estimatedRevenue" } }'))

cassette("youtube-video-new", "YouTube Analytics has nothing yet of the newest post", NETWORK, step(
    "GET", "youtubeanalytics.googleapis.com", "/v2/reports", f"{PUBLISH}/youtube-analytics/video-empty.http", query='{ filters = "video==e2eArchive3" }'))

MEDIA = {
    "numbered": ("17900000000000101", "reel", "DXarchive01"),
    "few": ("17900000000000102", "reel", "DXarchive02"),
    "new": ("17900000000000103", "reel", "DXarchive03"),
    "feed": ("17900000000000105", "p", "DXarchive05"),
    "whole": ("17900000000000106", "reel", "DXarchive06"),
}
GRAPH = "graph.facebook.com"
cassette("instagram-listing", "Instagram listing of an account's media: four Reels and a feed post", NETWORK, step(
    "GET", GRAPH, "/v25.0/{user}/media", answer("instagram-listing", {"data": [
        {"id": number, "permalink": f"https://www.instagram.com/{kind}/{code}/", "shortcode": code, "timestamp": "2026-12-20T21:10:00+0000"}
        for number, kind, code in MEDIA.values()]})))


def reel(views, reach, likes, comments, shares, saves, interactions, average, total):
    told = {"views": views, "reach": reach, "likes": likes, "comments": comments, "shares": shares, "saved": saves,
            "total_interactions": interactions, "ig_reels_avg_watch_time": average, "ig_reels_video_view_total_time": total}
    return {"data": [{"name": name, "period": "lifetime", "values": [{"value": value}]} for name, value in told.items() if value is not None]}


def insights(name, call, number, *files):
    cassette(name, call, NETWORK, *(step("GET", GRAPH, f"/v25.0/{number}/insights", file) for file in files))


insights("instagram-reel", "Instagram insights of a Reel, its reach left out", MEDIA["numbered"][0],
         answer("instagram-reel", reel(48210, None, 2310, 92, 181, 106, 2689, 7342, 353957820)))
insights("instagram-whole", "Instagram insights of a Reel with every number", MEDIA["whole"][0],
         answer("instagram-whole", reel(18340, 15120, 1204, 61, 97, 143, 1505, 9180, 168361200)))
insights("instagram-few-viewers", "Instagram insights refused: not enough viewers", MEDIA["few"][0],
         f"{PUBLISH}/instagram-insights/not-enough-viewers.http")
insights("instagram-new", "Instagram insights of a Reel under two days old: none yet", MEDIA["new"][0],
         f"{PUBLISH}/instagram-insights/insights-empty.http")
insights("instagram-feed", "Instagram insights of a feed post: the Reels' metrics refused, then its own", MEDIA["feed"][0],
         f"{PUBLISH}/instagram-insights/feed-metric-refused.http", f"{PUBLISH}/instagram-insights/feed-insights.http")
insights("instagram-gone", "Instagram insights of a deleted Reel", "17900000000000104", f"{PUBLISH}/instagram-insights/media-gone.http")

TIKTOK = ("POST", "open.tiktokapis.com", "/v2/video/query/")
cassette("tiktok-posts", "TikTok numbers of an account's two posts, one of them made private", NETWORK, step(*TIKTOK, answer("tiktok-posts", {
    "data": {"videos": [{"id": "7301234567890123456", "create_time": 1797000000, "view_count": 125400, "like_count": 9810,
                         "comment_count": 312, "share_count": 88}], "cursor": 0, "has_more": False},
    "error": {"code": "ok", "message": "", "log_id": "20261220070000FIXTURE0001"}})))
cassette("tiktok-gone", "TikTok leaves out a post made private", NETWORK, step(*TIKTOK, answer("tiktok-gone", {
    "data": {"videos": [], "cursor": 0, "has_more": False}, "error": {"code": "ok", "message": "", "log_id": "20261220070000FIXTURE0002"}})))
cassette("tiktok-no-scope", "TikTok refuses the numbers: the permission was taken back", NETWORK,
         step(*TIKTOK, f"{PUBLISH}/tiktok-video-query/scope-not-authorized.http"))

(HERE.parent / "numbers.toml").write_text(
    "# What the decision engine and the networks answer about the ideas, the niches\n# and the posts of the showcase. Written by `answers/numbers.py`: change it there.\n\n"
    + "\n".join(out), newline="\n")
