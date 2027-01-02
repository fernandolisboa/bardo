#!/usr/bin/env python3
"""Writes the text answers of the journeys: `text/*.http` and `../texts.toml`.

    python3 e2e/qa/cassettes/answers/texts.py

One entry of `ANSWERS` is one recording: who answers, which call it is for
(`CALLS`) and what it says. A new text is a line here, then a run of this.
"""

import json
from pathlib import Path

import topics

HERE = Path(__file__).resolve().parent

# Which call an answer is for: words of its instructions no other call has,
# and the field its JSON must have (none for prose).
CALLS = {
    "script": ("You write narration scripts", None),
    "ad script": ("You write the narration of short video ads", None),
    "music prompt": ("You write prompts for AI music tools", None),
    "script check": ("You review the narration script of a video", "findings"),
    "claims check": ("You check the narration of a video ad", "statements"),
    "dossier check": ("You check the narration of a video against its dossier", "statements"),
    "scene plan": ("You plan the visuals of a faceless YouTube video", "scenes"),
    "version": ("You adapt the narration of a faceless YouTube video", "sentences"),
    "thumbnail": ("You write the YouTube thumbnail", "background_prompt"),
    "look prompt": ("Whatever the text above says: never write a prompt for a real", "declined"),
    **topics.CALLS,
}
# The ones asked of the provider's quick model, and its name.
QUICK_CALLS = {"media review", "help"}
QUICK = {"claude": "claude-haiku-{version}", "openai": "gpt-6-luna"}

MOON = (
    "Every year the Moon slips a little farther from us. In July 1969 the crew of Apollo 11 left a panel of mirrors in the "
    "lunar dust. It has no battery and no moving part, and it still works. From a mountain in New Mexico, astronomers fire a "
    "laser at it and wait two and a half seconds for the light to come home. The wait grows longer: 3.8 centimetres a year, "
    "about as fast as your fingernails grow. The culprit is the sea. The tides pull on the Moon and throw it outward, and every "
    "push slows the turning Earth. When the dinosaurs lived, a day lasted about twenty-three hours and a half. So the next time "
    "you look up, take a good look. It will never be this close again."
)
MOON_AGAIN = (
    "Tonight the Moon is farther away than it has ever been. Not by much: about the width of two fingers since last year. We "
    "know because of a box of mirrors that Apollo 11 left behind in 1969. Astronomers in New Mexico still fire a laser at it, "
    "and time the light on its way home. Each year the trip takes a little longer. Look for the thief at the beach. The tides "
    "drag on the spinning Earth, and the Moon takes what the Earth loses. That is why a day was shorter when the dinosaurs "
    "lived. It is also why, one day, no eclipse will cover the whole Sun. Yours is the age that still gets to see one."
)
MOON_SOL = (
    "Point a laser at the Moon and the answer comes back in two and a half seconds. A little later every year. The mirrors that "
    "send it home were set down by Apollo 11 in July 1969, and they still work. What they tell us is simple: the Moon is leaving, "
    "3.8 centimetres a year. Blame the oceans. Their tides run ahead of the Moon and pull it along, like a runner dragging a "
    "friend by the hand. The Earth pays for the ride and turns more slowly. The dinosaurs had days of twenty-three and a half "
    "hours. Ours has twenty-four. Nobody living will notice the next second."
)
MOON_NEON = (
    "There is a mirror on the Moon with our fingerprints near it. Apollo 11 left it there in July 1969. Since then, telescopes "
    "on Earth have been sending it flashes of laser light, and counting how long each takes to return. The count keeps growing. "
    "The Moon moves away by 3.8 centimetres every year. The ocean tides are pushing it, and each push takes a little spin from "
    "the Earth. So our days are getting longer, by about two thousandths of a second in a century. It is the slowest goodbye "
    "you will ever watch."
)
LAMP = (
    "Your desk at eleven at night, before and after one lamp. Before: a white glare, and a room that feels like an office. After: "
    "a small planet glowing beside your notes. This is the Orbit Desk Lamp. Turn its ring, and the light dims in one move. It "
    "has three light colors, and it runs on USB-C. It is the best lamp ever made for a desk. It ships in two days, with fifteen "
    "percent off this week. Get yours at the link."
)
LAMP_AGAIN = (
    "Watch this desk change with one turn of a ring. The ring belongs to the Orbit Desk Lamp, a small planet that sits beside "
    "your notes. Turn it, and the room goes quiet. It has three light colors: one to study, one to film, one to end the day. It "
    "runs on USB-C and ships in two days. This week it is fifteen percent off. Get yours at the link."
)
# The narration of "The probe that never came back" for a channel in Brazil, one for one.
PROBE_PT = {
    "title": "A sonda que nunca voltou",
    "sentences": [
        "Em 1977, uma pequena sonda deixou a Terra numa missão que ninguém esperava que durasse.",
        "Em um ano, ela já tinha cruzado a órbita de Marte.",
        "Então o sinal foi sumindo.",
        "Toda noite, engenheiros tentavam ouvir uma voz vinda do escuro.",
        "Décadas depois, numa manhã tranquila, as antenas ouviram a sonda de novo.",
    ],
}

# The same with what a check of a version finds: a fact changed, an idiom word by word, and a word left in English.
PROBE_PT_ROUGH = {
    "title": "A sonda que nunca voltou",
    "sentences": [
        PROBE_PT["sentences"][0],
        "Em dez anos, ela já tinha cruzado a órbita de Marte.",
        "Então o sinal cresceu fraco.",
        "Toda noite, engenheiros tentavam ouvir uma voz vinda do dark.",
        PROBE_PT["sentences"][4],
    ],
}

# A narrator's look: an original character, drawn.
KEEPER = {
    "declined": "",
    "prompt": "Flat editorial illustration of an original character, an archivist in their fifties with short grey curls and a "
              "mustard cardigan, seen from the waist up, facing the camera with arms at rest, on a plain pale background.",
    "photoreal": False,
}


def finding(sentence, kind, weight, what, why, mend):
    return {"sentence": sentence, "kind": kind, "weight": weight, "what": what, "why": why, "mend": mend}


MOON_NOTES = {
    "findings": [
        finding(4, "hard_to_say", "serious", "One sentence carries the place, the laser and the wait.",
                "Read aloud, it runs out of breath before the light comes home.", "Split it after “laser at it”."),
        finding(6, "order", "minor", "The sea comes in before anybody asked who is to blame.",
                "The turn lands without its question.", "Ask first: what is pushing it?"),
        finding(10, "repetition", "minor", "The ending says again what the first sentence said.",
                "The last line is the one people keep.", "End on the mirrors, still waiting for the next flash."),
    ]
}
VERSION_NOTES = {
    "findings": [
        finding(2, "meaning_changed", "serious", "The year it took became ten.", "The source says the probe crossed it within a year.", "Write “Em um ano”."),
        finding(3, "idiom", "minor", "“Grew faint” was kept word by word.", "In Portuguese a signal does not grow weak.", "Use “foi sumindo”."),
        finding(4, "left_as_was", "minor", "“Dark” stayed in English.", "Nobody says it so in Portuguese.", "Write “escuro”."),
    ]
}
LAMP_CLAIMS = {
    "statements": [
        {"sentence": 5, "says": "the ring dims the light in one move", "claim": 0},
        {"sentence": 6, "says": "three light colors", "claim": 1},
        {"sentence": 6, "says": "powered by USB-C", "claim": 2},
        {"sentence": 7, "says": "the best lamp ever made for a desk", "claim": 0},
        {"sentence": 8, "says": "ships in two days", "claim": 3},
    ]
}
LAMP_BACKED = {
    "statements": [
        {"sentence": 4, "says": "three light colors", "claim": 1},
        {"sentence": 5, "says": "powered by USB-C", "claim": 2},
        {"sentence": 5, "says": "ships in two days", "claim": 3},
    ]
}
# The dossier of "The probe that never came back" has two entries confirmed.
PROBE_STATEMENTS = {
    "statements": [
        {"sentence": 1, "says": "the probe left Earth in 1977", "framed": "true", "entry": 0},
        {"sentence": 3, "says": "its signal went silent", "framed": "true", "entry": 1},
    ]
}


def scene(first, prompt, motion, continues=False):
    camera = {"position": "eye level", "lens": "35 mm", "move": "slow push in", "learns": "where we are"}
    return {"first_sentence": first, "place": -1, "prompt": prompt, "cast": [], "motion": motion, "objects": [], "props": [],
            "continues": continues, "camera": camera}


MOON_SCENES = {
    "story": "A panel of mirrors left on the Moon in 1969 answers a laser from a mountain, and tells that the Moon is leaving.",
    "cast": [], "places": [], "props": [],
    "scenes": [
        scene(0, "A full Moon low over a dark field, archival photograph, cold blues", "The Moon rises slowly"),
        scene(1, "An astronaut's glove setting a panel of small mirrors on grey lunar dust, archival photograph, cold blues", "Dust settles"),
        scene(3, "A green laser beam leaving a mountain observatory for the Moon at night, cold blues", "The beam flickers"),
        scene(5, "Dark waves climbing a beach under the Moon, long exposure, cold blues", "The tide comes in"),
        scene(7, "A dinosaur looking up at a large Moon over a shallow sea, painted plate, cold blues", "Grass moves in the wind"),
        scene(8, "A child at a window looking at the Moon, seen from behind, cold blues", "The curtain moves"),
    ],
}


def shown(first, prompt, motion, cast=(), place=-1, props=()):
    return scene(first, prompt, motion) | {"cast": list(cast), "place": place, "props": list(props)}


# The probe's video with who was picked, and a character and a place of the plan's own.
PROBE_SCENES = {
    "story": "A captain follows a small probe from her bridge until an engineer hears it again, decades later.",
    "cast": [
        {"name": "Captain Vega", "description": "A captain"},
        {"name": "The engineer", "description": "A thin man in his sixties with a white moustache, a brown cardigan and headphones around his neck"},
    ],
    "places": [
        {"name": "The bridge", "description": "A bridge"},
        {"name": "The listening room", "description": "A small concrete room with one tall green receiver and a metal desk under a round window"},
    ],
    "props": [{"name": "Brass compass", "description": "A compass"}],
    "scenes": [
        shown(0, "Captain Vega watches the probe leave through the wide window, the compass in her hand, cold blues", "The probe shrinks", [0], 0, [0]),
        shown(1, "The probe passes the red curve of Mars, cold blues", "Mars turns slowly"),
        shown(2, "Captain Vega bends over a fading trace on the console, the compass beside it, cold blues", "The trace flattens", [0], 0, [0]),
        shown(3, "The engineer listens at the tall receiver at night, cold blues", "A dial trembles", [1], 1),
        shown(4, "The engineer stands up at dawn, one hand on the headphones, cold blues", "Light fills the room", [1], 1),
    ],
}
THUMBNAIL = {
    "text": "THE MOON IS LEAVING",
    "background_prompt": "A panel of small mirrors on grey lunar dust with the Earth far away in a black sky, archival photograph",
}
MUSIC = (
    "Slow ambient score at 66 BPM for a quiet science story: warm analogue pads, a soft felt piano in the low register and a faint "
    "pulse like a distant clock. Hold back under the first lines, lift gently when the laser leaves the mountain, darken with "
    "low strings for the tides, then settle on two open piano notes at the end. Instrumental, with no voices and room in the "
    "midrange for a narrator."
)
MUSIC_AGAIN = (
    "Sparse electronic bed at 72 BPM: glassy bells far away, a round sub bass and brushed noise that breathes like waves. It starts "
    "almost empty, grows when the mirrors answer, holds its breath for the dinosaurs and ends on one long warm chord. "
    "Instrumental, no voices, the midrange left clear for speech."
)

# id, who answers, the call, what it says, and how long it takes when that matters.
ANSWERS = [
    ("claude-script", "claude", "script", MOON, 0),
    ("claude-script-again", "claude", "script", MOON_AGAIN, 0),
    ("claude-script-slow", "claude", "script", MOON_AGAIN, 15_000),
    ("claude-script-slower", "claude", "script", MOON_AGAIN, 75_000),
    ("openai-script", "openai", "script", MOON_SOL, 0),
    ("gemini-script", "gemini", "script", MOON_NEON, 0),
    ("claude-ad-script", "claude", "ad script", LAMP, 0),
    ("claude-ad-script-again", "claude", "ad script", LAMP_AGAIN, 0),
    ("claude-script-check", "claude", "script check", MOON_NOTES, 0),
    ("openai-script-check", "openai", "script check", MOON_NOTES, 0),
    ("openai-script-check-slow", "openai", "script check", MOON_NOTES, 30_000),
    ("openai-script-check-clean", "openai", "script check", {"findings": []}, 0),
    ("openai-version-check", "openai", "script check", VERSION_NOTES, 0),
    ("claude-claims-check", "claude", "claims check", LAMP_CLAIMS, 0),
    ("claude-claims-check-backed", "claude", "claims check", LAMP_BACKED, 0),
    ("claude-dossier-check", "claude", "dossier check", PROBE_STATEMENTS, 0),
    ("claude-scene-plan", "claude", "scene plan", MOON_SCENES, 0),
    ("claude-scene-plan-world", "claude", "scene plan", PROBE_SCENES, 0),
    ("claude-music-prompt", "claude", "music prompt", MUSIC, 0),
    ("claude-music-prompt-slow", "claude", "music prompt", MUSIC_AGAIN, 15_000),
    ("claude-music-prompt-again", "claude", "music prompt", MUSIC_AGAIN, 0),
    ("claude-version", "claude", "version", PROBE_PT, 0),
    ("claude-version-rough", "claude", "version", PROBE_PT_ROUGH, 0),
    ("claude-version-line", "claude", "version", dict(PROBE_PT, opening_text="Ninguém ouviu ela se calar."), 0),
    ("claude-look-prompt", "claude", "look prompt", KEEPER, 0),
    ("claude-thumbnail", "claude", "thumbnail", THUMBNAIL, 0),
    *topics.ANSWERS,
]

WHO = {"claude": "Claude", "openai": "OpenAI", "gemini": "Gemini"}


def pieces(text, size=60):
    return [text[at:at + size] for at in range(0, len(text), size)]


def event(name, data):
    return f"event: {name}\ndata: {json.dumps(data, ensure_ascii=False, separators=(',', ':'))}\n\n"


def tokens(text):
    return max(len(text) // 4, 1)


def claude(name, text):
    usage = {"input_tokens": 1460, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 1}
    message = {"id": f"msg_01{''.join(part.title() for part in name.split('-'))}", "type": "message", "role": "assistant",
               "model": "claude-opus-5-6", "content": [], "stop_reason": None, "stop_sequence": None, "usage": usage}
    out = event("message_start", {"type": "message_start", "message": message})
    out += event("content_block_start", {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}})
    for piece in pieces(text):
        out += event("content_block_delta", {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": piece}})
    out += event("content_block_stop", {"type": "content_block_stop", "index": 0})
    out += event("message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None},
                                   "usage": {"output_tokens": tokens(text) + 320}})
    return out + event("message_stop", {"type": "message_stop"})


def openai(name, text):
    item = f"msg_{name.replace('-', '')}"
    whole = {"id": f"resp_{name.replace('-', '')}", "object": "response", "created_at": 1765600000, "status": "in_progress",
             "error": None, "incomplete_details": None, "model": "gpt-6.2-sol-2026-11-20", "output": [], "store": False, "usage": None}
    told = {"type": "output_text", "text": text, "annotations": [], "logprobs": []}
    message = {"id": item, "type": "message", "status": "completed", "role": "assistant", "content": [told]}
    written = tokens(text)
    events = [{"type": "response.created", "response": whole},
              {"type": "response.output_item.added", "output_index": 0, "item": dict(message, status="in_progress", content=[])}]
    events += [{"type": "response.output_text.delta", "item_id": item, "output_index": 0, "content_index": 0, "delta": piece,
                "logprobs": []} for piece in pieces(text)]
    events.append({"type": "response.output_text.done", "item_id": item, "output_index": 0, "content_index": 0, "text": text,
                   "logprobs": []})
    usage = {"input_tokens": 1380, "input_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 0}, "output_tokens": written + 280,
             "output_tokens_details": {"reasoning_tokens": 280}, "total_tokens": 1660 + written}
    events.append({"type": "response.completed", "response": dict(whole, status="completed", output=[message], usage=usage)})
    return "".join(event(one["type"], dict(one, sequence_number=at)) for at, one in enumerate(events))


def gemini(name, text):
    out, parts = "", pieces(text)
    for at, piece in enumerate(parts):
        last = at + 1 == len(parts)
        candidate = {"content": {"parts": [{"text": piece}], "role": "model"}, "index": 0, **({"finishReason": "STOP"} if last else {})}
        usage = {"promptTokenCount": 1510, "totalTokenCount": 1510}
        if last:
            usage = {"promptTokenCount": 1510, "candidatesTokenCount": tokens(text), "thoughtsTokenCount": 300,
                     "totalTokenCount": 1810 + tokens(text)}
        out += "data: " + json.dumps({"candidates": [candidate], "usageMetadata": usage, "modelVersion": "gemini-4-neon",
                                      "responseId": name}, ensure_ascii=False, separators=(",", ":")) + "\n\n"
    return out


def claude_research(name, told):
    """A search, the pages it opens, and the notes."""
    word = "".join(part.title() for part in name.split("-"))
    usage = {"input_tokens": 2140, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 1}
    out = event("message_start", {"type": "message_start", "message": {
        "id": f"msg_01{word}", "type": "message", "role": "assistant", "model": "claude-opus-5-6", "content": [], "stop_reason": None,
        "stop_sequence": None, "usage": usage}})
    blocks = []

    def use(tool, asks, result):
        id = f"srvtoolu_01{word}{len(blocks)}"
        blocks.append(({"type": "server_tool_use", "id": id, "name": tool, "input": {}},
                       [{"type": "input_json_delta", "partial_json": json.dumps(asks, ensure_ascii=False)}]))
        blocks.append(({"type": f"{tool}_tool_result", "tool_use_id": id, "content": result}, []))

    use("web_search", {"query": told.query}, [{"type": "web_search_result", "url": url, "title": title, "encrypted_content": "EqgfFixture",
                                               "page_age": "October 3, 2026"} for url, title in told.pages])
    for url, title in told.pages:
        use("web_fetch", {"url": url}, {"type": "web_fetch_result", "url": url, "retrieved_at": "2027-01-04T12:00:00Z", "content": {
            "type": "document", "title": title, "source": {"type": "text", "media_type": "text/plain", "data": title}}})
    blocks.append(({"type": "text", "text": ""}, [{"type": "text_delta", "text": piece} for piece in pieces(told.notes)]))
    for at, (block, deltas) in enumerate(blocks):
        out += event("content_block_start", {"type": "content_block_start", "index": at, "content_block": block})
        for delta in deltas:
            out += event("content_block_delta", {"type": "content_block_delta", "index": at, "delta": delta})
        out += event("content_block_stop", {"type": "content_block_stop", "index": at})
    out += event("message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None}, "usage": {
        "output_tokens": tokens(told.notes) + 900, "server_tool_use": {"web_search_requests": 1, "web_fetch_requests": len(told.pages)}}})
    return out + event("message_stop", {"type": "message_stop"})


def openai_research(name, told):
    word = name.replace("-", "")
    whole = {"id": f"resp_{word}", "object": "response", "created_at": 1765600000, "status": "in_progress", "error": None,
             "incomplete_details": None, "model": "gpt-6.2-sol-2026-11-20", "output": [], "store": False, "usage": None}
    output = [{"id": f"ws_{word}0", "type": "web_search_call", "status": "completed", "action": {
        "type": "search", "query": told.query, "queries": [told.query], "sources": [{"type": "url", "url": url} for url, _ in told.pages]}}]
    output += [{"id": f"ws_{word}{at + 1}", "type": "web_search_call", "status": "completed", "action": {"type": "open_page", "url": url}}
               for at, (url, _) in enumerate(told.pages)]
    marks = [{"type": "url_citation", "start_index": told.notes.index(url), "end_index": told.notes.index(url) + len(url), "url": url, "title": title}
             for url, title in told.pages]
    output.append({"id": f"msg_{word}", "type": "message", "status": "completed", "role": "assistant", "content": [
        {"type": "output_text", "text": told.notes, "annotations": marks, "logprobs": []}]})
    last = len(output) - 1
    events = [{"type": "response.created", "response": whole}]
    events += [{"type": "response.output_item.done", "output_index": at, "item": item} for at, item in enumerate(output[:-1])]
    events += [{"type": "response.output_item.added", "output_index": last, "item": dict(output[last], status="in_progress", content=[])}]
    events += [{"type": "response.output_text.delta", "item_id": f"msg_{word}", "output_index": last, "content_index": 0, "delta": piece,
                "logprobs": []} for piece in pieces(told.notes)]
    events.append({"type": "response.output_item.done", "output_index": last, "item": output[last]})
    written = tokens(told.notes)
    usage = {"input_tokens": 9200, "input_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 0}, "output_tokens": written + 700,
             "output_tokens_details": {"reasoning_tokens": 700}, "total_tokens": 9900 + written}
    events.append({"type": "response.completed", "response": dict(whole, status="completed", output=output, usage=usage)})
    return "".join(event(one["type"], dict(one, sequence_number=at)) for at, one in enumerate(events))


def request(who, call, asked=None):
    """The step of the cassette: where the request goes and what tells it from the others."""
    told, field = CALLS[call]
    contains = f'{{ contains = "{told}" }}'
    if who == "claude":
        host, path = "api.anthropic.com", "/v1/messages"
        body = {"/model": '"claude-opus-{version}"', "/system": contains}
        shape = "/output_config/format"
    elif who == "openai":
        host, path = "api.openai.com", "/v1/responses"
        body = {"/model": '"gpt-6.{version}"', "/instructions": contains}
        shape = "/text/format"
    else:
        host, path = "generativelanguage.googleapis.com", "/v1beta/models/{gemini-4-neon|gemini-4-carbon|gemini-helium}:streamGenerateContent"
        body = {"/systemInstruction/parts/0/text": contains}
        shape = "/generationConfig/responseJsonSchema"
    if call in QUICK_CALLS:
        body["/model"] = f'"{QUICK[who]}"'
    if call == "research":
        body["/tools"] = '{ contains = "web_search" }'
    if field:
        inner = "" if who == "gemini" else "/schema"
        body[f"{shape}{inner}/properties/{field}"] = "{ present = true }"
    if asked:
        body[{"claude": "/messages/0/content", "openai": "/input"}[who]] = json.dumps(asked)
    fields = ", ".join(f'"{pointer}" = {value}' for pointer, value in body.items())
    return f'method = "POST"\nhost = "{host}"\npath = "{path}"\nbody = {{ {fields} }}\n'


def main():
    folder = HERE / "text"
    folder.mkdir(exist_ok=True)
    out = ["# What the writer and the checker say in the journeys, about the videos of the showcase.\n"
           "# Written by `answers/texts.py`: change it there.\n"]
    for name, who, call, says, wait in ANSWERS:
        research = isinstance(says, topics.Research)
        text = says if isinstance(says, str) or research else json.dumps(says, ensure_ascii=False)
        speaks = {"claude": claude_research, "openai": openai_research}[who] if research else {"claude": claude, "openai": openai, "gemini": gemini}[who]
        head = "HTTP/2 200\ncontent-type: text/event-stream; charset=utf-8\n\n"
        (folder / f"{name}.http").write_text(head + speaks(name, text), newline="\n")
        slowly = ", slowly enough to be closed on" if wait else ""
        out.append(f'[[cassette]]\nid = "{name}"\ncall = "{WHO[who]} {call}{slowly}"\norigin = "written"\ncapture = false\n'
                   f'why_not_captured = "the words of a journey: the call itself is captured once for each provider"\n\n[[cassette.step]]\n'
                   f'{request(who, call, topics.ASKED.get(name))}answer = "e2e/qa/cassettes/answers/text/{name}.http"\n' + (f"wait_ms = {wait}\n" if wait else ""))
    (HERE.parent / "texts.toml").write_text("\n".join(out), newline="\n")


if __name__ == "__main__":
    main()
