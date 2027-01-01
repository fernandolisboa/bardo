"""Builds places.tsv, sea.png and dry.png from Natural Earth (public domain).

python build.py <folder with the unzipped shapefiles> <folder to write in>
Needs pyshp, numpy and pillow. Natural Earth 5.1: the 10m populated places,
geography regions (polygons, points, elevation points), marine polygons,
lakes, rivers and ocean, and the 50m countries.
"""
import sys, math
import shapefile
from PIL import Image, ImageDraw, ImageFilter

IN, OUT = sys.argv[1:3]
def rows(name):
    for one in shapefile.Reader(f"{IN}/{name}", encoding="utf-8").iterShapeRecords():
        yield one.shape, {key.lower(): value for key, value in one.record.as_dict().items()}

def rings(shape):
    ends = list(shape.parts) + [len(shape.points)]
    return [shape.points[a:b] for a, b in zip(ends, ends[1:])]

def area(ring):
    return sum(x1 * y2 - x2 * y1 for (x1, y1), (x2, y2) in zip(ring, ring[1:])) / 2

def crossings(all_rings, y):
    found = []
    for ring in all_rings:
        for (x1, y1), (x2, y2) in zip(ring, ring[1:]):
            if (y1 > y) != (y2 > y):
                found.append(x1 + (y - y1) * (x2 - x1) / (y2 - y1))
    return sorted(found)

def holds(all_rings, x, y):
    return sum(cross > x for cross in crossings(all_rings, y)) % 2 == 1

def inside(shape):
    """The middle of the largest part, or of its widest stretch at that height."""
    every = rings(shape)
    big = max(every, key=lambda ring: abs(area(ring)))
    size = area(big)
    if abs(size) < 1e-9:
        return big[0]
    cx = sum((x1 + x2) * (x1 * y2 - x2 * y1) for (x1, y1), (x2, y2) in zip(big, big[1:])) / (6 * size)
    cy = sum((y1 + y2) * (x1 * y2 - x2 * y1) for (x1, y1), (x2, y2) in zip(big, big[1:])) / (6 * size)
    if holds(every, cx, cy):
        return cx, cy
    line = crossings(every, cy)
    pairs = list(zip(line[::2], line[1::2]))
    if not pairs:
        return big[0]
    a, b = max(pairs, key=lambda pair: pair[1] - pair[0])
    return (a + b) / 2, cy

COUNTRIES = [(rings(shape), shape.bbox, held) for shape, held in rows("ne_50m_admin_0_countries")]
def country(x, y):
    for every, (a, b, c, d), held in COUNTRIES:
        if a <= x <= c and b <= y <= d and holds(every, x, y):
            return code(held["iso_a2_eh"])
    return ""

def code(text):
    text = (text or "").strip()
    return text if len(text) == 2 and text.isalpha() else ""

def text(value):
    return " ".join(str(value or "").replace("\0", " ").split())

# Natural Earth's Portuguese is that of Portugal: these are Brazil's.
BRAZIL = {
    "Belarus": "Belarus", "Benin": "Benin", "Cayman Islands": "Ilhas Cayman", "Czech Republic": "Tchéquia",
    "Djibouti": "Djibuti", "Faroe Islands": "Ilhas Faroé", "Ireland": "Irlanda", "Malawi": "Malaui", "Mauritius": "Maurício",
    "Saint Barthélemy": "São Bartolomeu", "Seychelles": "Seicheles", "New York City": "Nova York", "Riyadh": "Riad",
    "Copenhagen": "Copenhague", "Stuttgart": "Stuttgart",
}
SPELT = {
    "Arménia": "Armênia", "Estónia": "Estônia", "Irão": "Irã", "Quénia": "Quênia", "Letónia": "Letônia", "Madagáscar": "Madagascar",
    "Mónaco": "Mônaco", "Caledónia": "Caledônia", "Macedónia": "Macedônia", "Polónia": "Polônia", "Roménia": "Romênia",
    "Eslovénia": "Eslovênia", "Vietname": "Vietnã", "Iémen": "Iêmen", "Moscovo": "Moscou", "Iorque": "York", "Amesterdão": "Amsterdã",
    "Bagdade": "Bagdá", "Teerão": "Teerã", "Patagónia": "Patagônia", "Boémia": "Boêmia", "Jónicas": "Jônicas", "Fénix": "Fênix",
    "Colónia": "Colônia", "Génova": "Gênova", "Roterdão": "Roterdã", "Cónia": "Cônia", "Cirénia": "Cirênia", "Jónico": "Jônico",
}
def brazilian(kind, english, portuguese):
    if kind in ("=", "country", "town", "islands", "island") and english in BRAZIL:
        return BRAZIL[english]
    return " ".join(SPELT.get(word, word) for word in portuguese.split(" "))

out = []
def put(kind, held, x, y, where=None):
    english = text(held.get("name_en")) or text(held.get("name"))
    if not english or abs(y) > 80:
        return
    if english.isupper():
        english = english.title()
    portuguese = brazilian(kind, english, text(held.get("name_pt")) or english)
    own = text(held.get("name"))
    if own.isupper() or own in (english, portuguese):
        own = ""
    x = (x + 180) % 360 - 180
    out.append((kind, int(held.get("scalerank") or 0), country(x, y) if where is None else where, f"{y:.3f}", f"{x:.3f}", english, portuguese, own))

for _, held in rows("ne_50m_admin_0_countries"):
    put("country", held, held["label_x"], held["label_y"], code(held["iso_a2_eh"]))
for shape, held in rows("ne_10m_populated_places"):
    put("town", held, *shape.points[0], code(held["iso_a2"]))
KINDS = {
    "range/mtn": "mountains", "foothills": "mountains", "mountain": "mountain", "pole": None, "spot elevation": "mountain",
    "island": "island", "island group": "islands", "desert": "desert", "plateau": "plateau", "basin": "basin", "valley": "valley",
    "gorge": "valley", "plain": "plain", "lowland": "plain", "delta": "delta", "coast": "coast", "cape": "cape", "peninsula": "peninsula",
    "pen/cape": "peninsula", "isthmus": "isthmus", "geoarea": "region", "wetlands": "plain", "tundra": "plain", "depression": "basin",
    "continent": None, "dragons-be-here": None, "waterfall": "waterfall",
}
for name in ("regions_polys", "regions_points", "regions_elevation_points"):
    for shape, held in rows(f"ne_10m_geography_{name}"):
        kind = KINDS.get(held["featurecla"].lower(), "region")
        if kind:
            put(kind, held, *(inside(shape) if name == "regions_polys" else shape.points[0]))
for shape, held in rows("ne_10m_geography_marine_polys"):
    if held["featurecla"].lower() != "ocean":
        put("sea", held, *inside(shape), "")
for shape, held in rows("ne_10m_lakes"):
    put("lake", held, *inside(shape))
rivers = {}
for shape, held in rows("ne_10m_rivers_lake_centerlines"):
    name = text(held.get("name_en")) or text(held.get("name"))
    line = max(rings(shape), key=len) if shape.points else []
    if name and len(line) > len(rivers.get((name, held.get("wikidataid")), ([], None))[0]):
        rivers[(name, held.get("wikidataid"))] = (line, held)
for line, held in rivers.values():
    put("river", held, *line[len(line) // 2])

seen, kept = set(), []
for one in sorted(out, key=lambda one: (one[1], one[5], one[0], one[3])):
    key = (one[0], one[5], round(float(one[3])), round(float(one[4])))
    if key not in seen:
        seen.add(key)
        kept.append(one)
with open(f"{OUT}/places.tsv", "w", encoding="utf-8", newline="\n") as to:
    for shape, held in sorted(rows("ne_50m_admin_0_countries"), key=lambda one: one[1]["name_en"]):
        if code(held["iso_a2_eh"]):
            english = text(held["name_en"])
            to.write("\t".join(["=", code(held["iso_a2_eh"]), english, brazilian("=", english, text(held["name_pt"]))]) + "\n")
    for one in kept:
        to.write("\t".join(map(str, one)) + "\n")

W, H = 7200, 3600
sea = Image.new("1", (W, H), 0)
pen = ImageDraw.Draw(sea)
for shape, _ in rows("ne_10m_ocean"):
    every = rings(shape)
    for hole in (False, True):
        for ring in every:
            # The outer rings of a shapefile go clockwise.
            if (area(ring) > 0) == hole:
                pen.polygon([((x + 180) * 20, (90 - y) * 20) for x, y in ring], fill=0 if hole else 1)
sea.save(f"{OUT}/sea.png", optimize=True)

# Where the land is dry, with soft edges: the deserts and what is as bare.
DRY = {"Colorado Plateau", "Great Basin", "Iranian Plateau", "Armenian Highlands", "Plateau of Tibet", "Tibetan Plateau", "Altiplano", "Puna de Atacama", "Patagonia", "Horn of Africa", "Arabian Peninsula", "Sinai Peninsula", "Tarim Basin", "Baja California Peninsula"}
dry = Image.new("L", (1440, 720), 0)
pen = ImageDraw.Draw(dry)
for shape, held in rows("ne_10m_geography_regions_polys"):
    if held["featurecla"] == "Desert" or held["name_en"] in DRY:
        for ring in rings(shape):
            pen.polygon([((x + 180) * 4, (90 - y) * 4) for x, y in ring], fill=255)
dry = dry.filter(ImageFilter.GaussianBlur(5)).resize((720, 360), Image.Resampling.BOX)
dry.point(lambda value: value // 17 * 17).save(f"{OUT}/dry.png", optimize=True)
print(len(kept), "places")
