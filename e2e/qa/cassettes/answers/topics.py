"""The words of the journeys of Ideas, the dossier and its media (#534):
what `texts.py` adds to its own `CALLS` and `ANSWERS`.

A research is a `Research`: the pages it opened and the notes it kept. The
entries written from it name only those pages.
"""


class Research:
    def __init__(self, query, pages, notes):
        self.query, self.pages, self.notes = query, pages, notes


CALLS = {
    "research": ("You research the topic of a narrated video", None),
    "research plan": ("You plan the next steps of a research", "questions"),
    "dossier entries": ("You write the entries of a video's dossier", "entries"),
    "story bible": ("You write the story bible of a narrated video", "entries"),
    "entries check": ("You check the entries of a video's dossier", "held"),
    "media review": ("You review pictures found in open media banks", "reviews"),
    "ideas": ("You develop video ideas for a faceless YouTube channel", "themes"),
    "scene chat": ("You help the user adjust one scene", "options"),
    "help": ("You answer questions about how to use Bardo", "steps"),
}

# The dossier of "The station that fell on Australia".

WIKI = "https://en.wikipedia.org/wiki/Skylab"
NASA = "https://www.nasa.gov/skylab/"
ESPERANCE = "https://en.wikipedia.org/wiki/Esperance,_Western_Australia"
THORNTON = "https://example.org/press/1979/skylab-prize"
LEGENDS = "https://example.org/legends/skylab-cow"
LESSONS = "https://example.org/space-law/after-skylab"

SKYLAB_OVERVIEW = Research(
    "Skylab re-entry 1979 Western Australia",
    [(WIKI, "Skylab"), (NASA, "Skylab - NASA"), (ESPERANCE, "Esperance, Western Australia")],
    f"Established facts.\n- Skylab, the first space station of the United States, was launched on 14 May 1973 ({WIKI}).\n"
    f"- Three crews lived in it, the last until February 1974 ({NASA}).\n"
    f"- A more active Sun swelled the upper atmosphere and pulled the station down years early ({NASA}).\n"
    f"- It came back on 11 July 1979 and pieces fell around Esperance, in Western Australia ({WIKI}).\n"
    f"- The Shire of Esperance sent NASA a fine of 400 Australian dollars for littering ({ESPERANCE}).\n\n"
    "Unclear: who found the first piece, and whether anybody was hurt.",
)
SKYLAB_QUESTION = Research(
    "Stan Thornton Skylab prize San Francisco",
    [(THORNTON, "The boy who won the Skylab prize")],
    f"- A newspaper in San Francisco offered 10,000 dollars for the first piece brought to its office ({THORNTON}).\n"
    f"- Stan Thornton, 17, of Esperance, found charred pieces on the roof of his shed and flew there with them ({THORNTON}).",
)
SKYLAB_AFTER = Research(
    "space debris rules after Skylab",
    [(LESSONS, "What changed after Skylab"), (ESPERANCE, "Esperance, Western Australia")],
    f"- In 2009 a radio host in California paid the fine with listeners' money ({ESPERANCE}).\n"
    f"- Large craft are now planned so that they come down over the empty South Pacific ({LESSONS}).",
)
SKYLAB_LEGENDS = Research(
    "Skylab legends cow killed",
    [(LEGENDS, "Did Skylab kill a cow?")],
    f"Legend, disputed: a piece is said to have killed a cow. It is told in bars and on forums; no record of the time has it ({LEGENDS}).",
)
SKYLAB_PLAN = {
    "questions": [
        "Who found the first piece, and what happened to it?",
        "Was anybody on the ground hurt?",
        "Did anybody ever pay the fine?",
    ],
    "media_terms": [
        {"term": "Skylab in orbit", "shows": "The station over the Earth, seen from the last crew's ship"},
        {"term": "Skylab debris Esperance", "shows": "A charred tank in the museum of Esperance"},
        {"term": "Western Australia outback", "shows": "Red, empty land from the air"},
        {"term": "1979 newspaper", "shows": "A front page of July 1979 about the station"},
    ],
}


def entry(mark, kind, name, text, *sources, when=""):
    return {"mark": mark, "kind": kind, "name": name, "when": when, "text": text, "sources": list(sources)}


SKYLAB_ENTRIES = [
    entry("fact", "thing", "Skylab", "The first space station of the United States, home to three crews.", WIKI, NASA),
    entry("fact", "event", "The launch", "Skylab left the ground with no crew, and lost a solar panel on the way up.", WIKI, when="14 May 1973"),
    entry("fact", "point", "", "A more active Sun swelled the upper air, and the air pulled the station down years early.", NASA),
    entry("fact", "event", "The fall", "The station broke up at night, and its pieces came down around Esperance.", WIKI, when="July 1979"),
    entry("fact", "point", "", "The Shire of Esperance sent NASA a fine of 400 Australian dollars for littering.", ESPERANCE),
    entry("fact", "place", "Esperance", "A port on the south coast of Western Australia, where most of the pieces were found.", ESPERANCE),
]
SKYLAB_MORE = SKYLAB_ENTRIES[:4] + [
    entry("fact", "person", "Stan Thornton", "The young man of Esperance who found charred pieces on his shed and flew to San Francisco with them.", THORNTON),
    entry("fact", "point", "", "A newspaper in San Francisco paid a prize for the first piece brought to its office.", THORNTON),
    entry("fact", "event", "The fine is paid", "A radio host in California paid the town's fine with money from listeners.", ESPERANCE, when="2009"),
    entry("fact", "point", "", "Nobody knows where the station's heart is now.", "https://example.org/never-read"),
]
SKYLAB_LEGEND = [
    entry("myth", "point", "", "It is said that a piece of the station killed a cow; no record of the time has it.", LEGENDS),
]
# Forty-five short ones, so that their check takes two requests.
SKYLAB_MANY = [
    entry("fact", "thing", f"Piece {word}", f"A piece of the station found near Esperance: {what}.", WIKI)
    for word, what in zip(
        ("A B C D E F G H I J K L M N O P Q R S T U V W X Y Z AA AB AC AD AE AF AG AH AI AJ AK AL AM AN AO AP AQ AR AS").split(),
        [f"{size} {thing}" for thing in ("oxygen tank", "piece of hull", "water tank", "strip of foil", "length of pipe")
         for size in ("a charred", "a bent", "a broken", "a melted", "a small", "a heavy", "a torn", "a black", "a whole")],
    )
]

OPENAI_SKYLAB = Research(
    "Skylab re-entry Esperance",
    [(WIKI, "Skylab"), (ESPERANCE, "Esperance, Western Australia")],
    f"- Skylab came back on 11 July 1979 over Western Australia ({WIKI}).\n"
    f"- Esperance sent NASA a fine for littering ({ESPERANCE}).",
)

# The dossier of "O navio que sumiu duas vezes", in Portuguese.
CELESTE = "https://pt.wikipedia.org/wiki/Mary_Celeste"
SHIP = Research(
    "Mary Celeste navio encontrado à deriva 1872",
    [(CELESTE, "Mary Celeste")],
    f"- O veleiro foi achado à deriva em dezembro de 1872, entre os Açores e Portugal, sem ninguém a bordo ({CELESTE}).\n"
    f"- O bote salva-vidas não estava lá; a carga, sim ({CELESTE}).",
)
SHIP_PLAN = {
    "questions": ["Por que a tripulação deixou um navio que ainda navegava?"],
    "media_terms": [{"term": "Mary Celeste", "shows": "An engraving of the brigantine under sail"}],
}
SHIP_ENTRIES = [
    entry("fact", "event", "O encontro", "Um navio que passava achou o veleiro à deriva, com as velas içadas e ninguém a bordo.", CELESTE, when="Dezembro de 1872"),
    entry("fact", "point", "", "O bote salva-vidas não estava no lugar; a carga e os pertences da tripulação, sim.", CELESTE),
]


def made(kind, name, text, when=""):
    return {"kind": kind, "name": name, "when": when, "text": text}


# Fiction for "Why the Moon drifts away", and more of it.
MOON_BIBLE = [
    made("person", "Ilse Varrow", "The last keeper of the laser on the mountain. She counts the Moon's distance every night and tells nobody the number."),
    made("person", "Tomas Reed", "A boy of eleven from the village below, who wants the Moon to stay."),
    made("place", "The Hollow Dome", "An observatory on a bare mountain, with one telescope, one laser and a stove."),
    made("place", "Lowtide", "The village at the foot of the mountain, where the sea comes a little less each year."),
    made("event", "The number", "Ilse reads the night's count and finds the Moon has moved a whole metre.", "Night 1"),
    made("event", "The climb", "Tomas climbs to the dome with a rope, to tie the Moon down.", "Night 2, before dawn"),
    made("event", "The answer", "The mirrors send back two flashes where one went out.", "Night 3"),
    made("event", "The goodbye", "Ilse turns the laser off and lets the boy look with his own eyes.", "Night 4"),
    made("point", "", "In this story the Moon leaves only when nobody is looking at it."),
]
MOON_BIBLE_MORE = [
    made("person", "Marta Reed", "Tomas's mother, who mends nets in Lowtide and has never looked through the telescope."),
    made("event", "The letter", "Ilse writes the true number on a card and leaves it under the stove for Tomas.", "Night 5"),
    made("point", "", "Whoever has looked through the telescope in the Hollow Dome remembers the distance for life."),
]
SHIP_BIBLE = [
    made("person", "Inês Calado", "A menina que se esconde no porão do navio e vê tudo o que os outros não contam."),
    made("person", "Mestre Anselmo", "O velho piloto, que jura já ter visto este navio afundar."),
    made("place", "O porão das velas", "O canto seco do navio onde Inês dorme, entre lonas e cordas."),
    made("event", "O sino", "O sino toca sozinho, e ninguém estava perto dele.", "Dia 1, à noite"),
    made("event", "O outro navio", "Anselmo vê na névoa um navio igual ao seu, com ele mesmo no leme.", "Dia 2, ao amanhecer"),
    made("event", "O bote", "Todos descem para o bote, menos Inês.", "Dia 3"),
    made("point", "", "Nesta história, quem diz o nome do navio em voz alta esquece o próprio."),
]
PROBE_BIBLE = [
    made("person", "Nora Pell", "A night operator at the antenna, invented for this story, who keeps listening after the others go home."),
    made("place", "Room 9", "The small room under the antenna where Nora keeps a chair, a lamp and a radio of her own."),
    made("event", "The empty chair", "Nora is told to stop listening, and comes back the next night.", "Night 1, after the silence"),
    made("event", "The other voice", "In the noise Nora hears her own call come back, a second late.", "Night 30"),
    made("point", "", "Nobody in the story ever learns what the probe saw."),
]


# What a script says, held against the dossier.


def said(sentence, says, framed, entry_number):
    return {"sentence": sentence, "says": says, "framed": framed, "entry": entry_number}


# "The probe that never came back", typed again as three statements: a fact,
# a legend told as true and a detail nothing backs. Its confirmed entries are
# the silence (1), the flight director (2) and the last picture (3, a myth).
PROBE_TOLD = {
    "statements": [
        said(1, "the probe went silent in August 1993", "true", 1),
        said(2, "one last picture was sent and kept secret", "true", 3),
        said(3, "an engineer painted the antenna red", "true", 0),
    ]
}
# The same with the legend told as one.
PROBE_MENDED = {
    "statements": [
        said(1, "the probe went silent in August 1993", "true", 1),
        said(2, "one last picture was sent and kept secret", "legend", 3),
    ]
}


# The checks of the entries a research wrote, by their place in the list.


def note(number, kind, weight, what, why, mend, other=0):
    return {"entry": number, "other": other, "kind": kind, "weight": weight, "what": what, "why": why, "mend": mend}


SKYLAB_NOTES = {
    "findings": [
        note(3, "notes_differ", "minor", "The entry says “years early”; the notes do not say how many.", "A viewer will ask how early.",
             "Say how early, or leave it at “early”."),
        note(6, "not_in_notes", "serious", "The entry says “most of the pieces” were found there; no note counts them.",
             "It would be told as fact, and nobody could show it.", "Say that pieces were found there."),
    ],
    "held": [1, 2, 4, 5],
}
# What is said of forty entries, then of the five left.
ALL_HELD = {"findings": [], "held": list(range(1, 41))}
REST_HELD = {"findings": [], "held": list(range(1, 6))}


# What the media review says of a batch of thumbnails.


def seen(number, fit, summary, reason, look, entries=(), warnings=()):
    return {"thumbnail": number, "summary": summary, "look": look, "fit": fit, "reason": reason, "entries": list(entries),
            "warnings": list(warnings)}


# The chat of the probe's first scene, which proposes a picture with a real person of its dossier in it.
SCENE_NAMED = {"reply": "I can put the flight director at the front, or leave the room empty.", "kind": "proposal", "recommended": 1, "options": [
    {"kind": "edit_image", "instruction": "Put the flight director, Ada Harwick, at the front console.", "prompt": "Ada Harwick at the front console of a 1990s control room, archival photo", "motion": ""},
    {"kind": "edit_image", "instruction": "Turn the launch pad into an empty control room at night.", "prompt": "An empty 1990s control room at night, one lamp on, archival photo", "motion": ""}]}

PICTURES = [
    (88, "A space probe in a clean room, with two people in white beside it.", "Shows the craft itself, at the right time.",
     "A colour photograph of the 1990s, soft light from above, fine grain."),
    (74, "A large dish antenna against the night sky.", "The place where the silence was heard.", "A colour photograph at night, cold light, wide framing."),
    (61, "A rocket leaving its pad at night.", "Fits the opening, but it is another rocket.", "A colour photograph, strong orange light, long exposure."),
    (35, "A drawing of a planet with rings.", "Another planet, and the style stands apart.", "A flat digital drawing in bright colours."),
]
MEDIA_REVIEW = {
    "reviews": [
        seen(n + 1, max(PICTURES[n % 4][0] - 3 * (n // 4), 5), PICTURES[n % 4][1], PICTURES[n % 4][2], PICTURES[n % 4][3],
             entries=[1] if n % 4 == 1 else [], warnings={2: ["watermark"], 4: ["text", "person"]}.get(n, []))
        for n in range(12)
    ]
}


# The review of what a run ahead found: the fits around the line it approves at, and the two warnings.
def run_review(fits, warnings):
    return {"reviews": [seen(n + 1, fits[n] if n < len(fits) else 40, *PICTURES[n % 4][1:], warnings=warnings.get(n + 1, [])) for n in range(12)]}


REVIEW_OF_A_RUN = run_review([70, 69, 96, 94, 88], {3: ["watermark"], 4: ["person"]})
REVIEW_PASSING_NONE = run_review([69, 64, 96, 52, 40], {3: ["watermark"]})


# Ideas for "space history".


def idea(title, angle, first_line):
    return {"title": title, "angle": angle, "first_line": first_line}


SHORT_IDEAS = [
    idea("The glove that is still in orbit", "An astronaut lost a glove in 1965. For a month it was the fastest piece of clothing in history.",
         "In 1965, a glove became the fastest piece of clothing ever made."),
    idea("The sandwich that went to space", "A pilot smuggled a sandwich aboard, and Congress had to talk about it.",
         "The most expensive sandwich in history was eaten by two people, in orbit."),
    idea("The dog they told us had come home", "What the official story said, and what was admitted decades later.",
         "For forty-five years, the world was told a lie about a dog."),
    idea("The pen that did not cost a million", "The story everybody repeats about a space pen, and what really happened.",
         "You have heard this story about a pen, and it is wrong."),
    idea("Two golf balls on the Moon", "Who hit them, how far they went, and why it took fifty years to measure.",
         "There are two golf balls on the Moon, and we only just found out how far they went."),
    idea("The man who fell back to Earth twice", "One test pilot, two jumps from the edge of space, one torn glove.",
         "His glove was torn, and he jumped anyway."),
    idea("The star map sewn into a suit", "A seamstress hid a mistake in a spacesuit, and it saved a seam.",
         "The suit that walked on the Moon was sewn by people who made bras."),
    idea("The quietest minute of Apollo 8", "Behind the Moon, with no radio, three men waited to see whether they would come back.",
         "For thirty-four minutes, nobody on Earth knew if they were alive."),
    idea("The tree that flew around the Moon", "Seeds went along with an astronaut; some of the trees are still growing.",
         "This tree has been around the Moon, and nobody put up a sign."),
    idea("The bolt that nearly ended Gemini 8", "A stuck thruster, a spin of one turn a second, and a calm voice.",
         "They were spinning once a second, and the sky was going dark."),
]
LONG_IDEAS = [
    idea("The station nobody wanted to save", "Why the first American station was left to fall, and who tried to stop it until the last week.",
         "There was a plan to save it, and a ship being built to do it."),
    idea("The woman who counted the way home", "How one mathematician's numbers were trusted over a computer's, mission by mission.",
         "He would not fly until she had checked the numbers."),
    idea("The Moon race the Soviets hid", "The rocket that exploded four times, and the secret kept until 1989.",
         "For twenty years they said there had been no race."),
    idea("The town built for a launch that never came", "A road, a school and a hotel, all waiting for a countdown.",
         "They built the town first, and then the rocket was cancelled."),
    idea("The engineer who said no", "The night before a launch, and the phone call that changed nothing.",
         "He said no, and then they asked him again."),
    idea("How a photograph changed the Earth", "The one picture nobody had planned to take, and what it did to politics.",
         "It was not on the list of pictures to take."),
    idea("The cosmonauts who landed among wolves", "A capsule in the wrong forest, two nights in the snow, and a gun in every kit since.",
         "They had been to space, and now they could hear wolves."),
    idea("The tapes that were recorded over", "Where the first images of the Moon walk went, and the three years it took to look.",
         "The best pictures of the Moon landing were taped over."),
    idea("The last three who were cut", "Three crews trained for the Moon and never went; what they did with the rest of their lives.",
         "They had their seats, their suits and their date."),
    idea("The rocket that flew on a bet", "A private launch with money for one more try, and what was at stake on it.",
         "There was money for one more rocket, and three had already failed."),
]
# The third one has no first line.
ONE_MUTE = [dict(one, first_line="") if at == 2 else one for at, one in enumerate(SHORT_IDEAS)]
# Two that are no ideas: one of the channel's own videos, and one it had.
WITH_A_COPY = [dict(SHORT_IDEAS[0], title="Voices from Apollo 13")] + LONG_IDEAS[:4]

ANSWERS = [
    ("claude-research-skylab", "claude", "research", SKYLAB_OVERVIEW, 0),
    ("claude-research-skylab-slow", "claude", "research", SKYLAB_OVERVIEW, 6_000),
    ("claude-research-skylab-question", "claude", "research", SKYLAB_QUESTION, 0),
    ("claude-research-skylab-question-slow", "claude", "research", SKYLAB_QUESTION, 60_000),
    ("claude-research-skylab-after", "claude", "research", SKYLAB_AFTER, 0),
    ("claude-research-skylab-legends", "claude", "research", SKYLAB_LEGENDS, 0),
    ("openai-research-skylab", "openai", "research", OPENAI_SKYLAB, 0),
    ("claude-research-ship", "claude", "research", SHIP, 0),
    ("claude-plan-skylab", "claude", "research plan", SKYLAB_PLAN, 0),
    ("claude-plan-skylab-slow", "claude", "research plan", SKYLAB_PLAN, 5_000),
    ("openai-plan-skylab", "openai", "research plan", SKYLAB_PLAN, 0),
    ("gemini-plan-skylab", "gemini", "research plan", SKYLAB_PLAN, 0),
    ("claude-plan-ship", "claude", "research plan", SHIP_PLAN, 0),
    ("claude-entries-skylab", "claude", "dossier entries", {"entries": SKYLAB_ENTRIES}, 0),
    ("claude-entries-skylab-slow", "claude", "dossier entries", {"entries": SKYLAB_ENTRIES}, 5_000),
    ("claude-entries-skylab-more", "claude", "dossier entries", {"entries": SKYLAB_MORE}, 0),
    ("claude-entries-skylab-many", "claude", "dossier entries", {"entries": SKYLAB_MANY}, 0),
    ("claude-entries-skylab-legend", "claude", "dossier entries", {"entries": SKYLAB_ENTRIES + SKYLAB_LEGEND}, 0),
    ("openai-entries-skylab", "openai", "dossier entries", {"entries": SKYLAB_ENTRIES[3:]}, 0),
    ("gemini-entries-skylab", "gemini", "dossier entries", {"entries": SKYLAB_ENTRIES}, 0),
    ("claude-entries-ship", "claude", "dossier entries", {"entries": SHIP_ENTRIES}, 0),
    ("claude-bible-moon", "claude", "story bible", {"entries": MOON_BIBLE}, 0),
    ("claude-bible-moon-slow", "claude", "story bible", {"entries": MOON_BIBLE}, 30_000),
    ("claude-bible-moon-more", "claude", "story bible", {"entries": MOON_BIBLE_MORE}, 0),
    ("claude-bible-ship", "claude", "story bible", {"entries": SHIP_BIBLE}, 0),
    ("claude-bible-probe", "claude", "story bible", {"entries": PROBE_BIBLE}, 0),
    ("claude-dossier-check-told", "claude", "dossier check", PROBE_TOLD, 0),
    ("claude-dossier-check-mended", "claude", "dossier check", PROBE_MENDED, 0),
    ("claude-dossier-check-none", "claude", "dossier check", {"statements": []}, 0),
    ("openai-dossier-check-told", "openai", "dossier check", PROBE_TOLD, 0),
    ("openai-dossier-check-told-slow", "openai", "dossier check", PROBE_TOLD, 5_000),
    ("openai-dossier-check-mended", "openai", "dossier check", PROBE_MENDED, 0),
    ("claude-entries-check", "claude", "entries check", SKYLAB_NOTES, 0),
    ("claude-entries-check-first", "claude", "entries check", ALL_HELD, 0),
    ("claude-entries-check-rest", "claude", "entries check", REST_HELD, 0),
    ("claude-scene-chat-named", "claude", "scene chat", SCENE_NAMED, 0),
    ("claude-media-review", "claude", "media review", MEDIA_REVIEW, 0),
    ("claude-media-review-again", "claude", "media review", MEDIA_REVIEW, 0),
    ("claude-media-review-slow", "claude", "media review", MEDIA_REVIEW, 30_000),
    ("claude-media-review-run", "claude", "media review", REVIEW_OF_A_RUN, 0),
    ("claude-media-review-none", "claude", "media review", REVIEW_PASSING_NONE, 0),
    ("openai-media-review", "openai", "media review", MEDIA_REVIEW, 0),
    ("openai-media-review-slow", "openai", "media review", MEDIA_REVIEW, 8_000),
    ("claude-ideas-short", "claude", "ideas", {"themes": SHORT_IDEAS}, 0),
    ("claude-ideas-long", "claude", "ideas", {"themes": LONG_IDEAS}, 0),
    ("claude-ideas-learned", "claude", "ideas", {"themes": WITH_A_COPY}, 0),
    ("claude-ideas-unresearched", "claude", "ideas", {"themes": SHORT_IDEAS}, 0),
    ("claude-ideas-one-mute", "claude", "ideas", {"themes": ONE_MUTE}, 0),
    ("claude-ideas-with-a-copy", "claude", "ideas", {"themes": WITH_A_COPY}, 0),
    ("openai-ideas", "openai", "ideas", {"themes": SHORT_IDEAS}, 0),
]


# What Ask Bardo says: the steps point at places of the video on screen.
def helps(reply, source, *steps):
    return {"kind": "answer", "reply": reply, "sources": [source], "look": [],
            "steps": [{"text": text, "place": place, "anchor": anchor} for text, place, anchor in steps]}


HELP = [
    ("claude-help-research", "how do I research the facts of my video?",
     helps("The dossier of the video holds its facts. A research fills it, and you confirm what it found.", "dossier#research",
           ("Open the **Dossier** stage of the video.", "videos/dossier", ""),
           ("On its Research tab, pick how deep the research goes and start it.", "videos/dossier", "dossier-research"))),
    ("claude-help-bible", "how do I write a story bible?",
     helps("A video marked Fiction has a story bible: its people, places and events, written before the script.", "dossier#story-bible",
           ("Say what the story should be, if you like, and press the button of the card.", "videos/dossier", "dossier-bible"))),
    ("claude-help-dossier-check", "how do I check the script against the dossier?",
     helps("The Script stage compares what the script states with the confirmed entries of the dossier.", "script#dossier-check",
           ("Press the button of the **Dossier check** card.", "videos/script", "script-claims"))),
    ("claude-help-banks", "how do I find open-licensed pictures for my video?",
     helps("The dossier searches media banks for pictures and footage you may use, with their credits.", "dossier#media-pool",
           ("Tick the terms to look for and search the banks.", "videos/dossier", "dossier-bank-search"))),
]
ANSWERS += [(name, "claude", "help", says, 0) for name, _, says in HELP]


# What the whole question has to hold, for the calls a check reads: `{x}`
# stands for any words.
PAST = (
    "{x}How this channel's own published videos did in their first 7 days, newest first.{x}- \"{x}\" (niche: {x}): {x} the channel's usual, {x} views{x}"
    "propose more of that. Copy none of these videos{x}"
)
ASKED = {
    "claude-ideas-short": "{x}Format of these video ideas: a Short, a vertical video of under a minute{x}under 4 minutes long): competition {x}"
    "Each idea is for a Short of under a minute{x}the first line: the very words{x}",
    "claude-ideas-long": "{x}Format of these video ideas: a long video, 8 to 10 minutes in landscape{x}Each idea is for a video of 8 to 10 minutes{x}"
    "the first line: the very words{x}",
    "claude-ideas-learned": PAST,
    "claude-ideas-unresearched": "{x}YouTube research on this niche: not run yet.{x}",
    **{name: "{x}" + asked + "{x}" for name, asked, _ in HELP},
}
