"""Downloads the test stills named in stills.toml, crops them and writes
them to stills/ at 1280 pixels on the longer side (JPEG quality 92, or PNG
for the drawn game scenes, whose flat colours JPEG would smear).

    python tools/stills.py            # from spikes/depth-motion-probe
"""

import io
import pathlib
import sys
import tomllib
import urllib.request

from PIL import Image

HERE = pathlib.Path(__file__).resolve().parent.parent
LONG = 1280


def main() -> int:
    table = tomllib.loads((HERE / "tools" / "stills.toml").read_text(encoding="utf-8"))
    out = HERE / "stills"
    out.mkdir(exist_ok=True)
    for still in table["still"]:
        request = urllib.request.Request(still["url"], headers={"User-Agent": "Mozilla/5.0"})
        data = urllib.request.urlopen(request, timeout=120).read()
        image = Image.open(io.BytesIO(data)).convert("RGB")
        w, h = image.size
        left, top, right, bottom = still["crop"]
        image = image.crop((round(left * w), round(top * h), round(right * w), round(bottom * h)))
        scale = LONG / max(image.size)
        if scale < 1:
            size = (round(image.width * scale), round(image.height * scale))
            image = image.resize(size, Image.LANCZOS)
        path = out / still["file"]
        if path.suffix == ".png":
            image.save(path, optimize=True)
        else:
            image.save(path, quality=92)
        print(f"{still['file']}: {image.width}x{image.height}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
