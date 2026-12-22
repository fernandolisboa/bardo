"""Cuts a character out of a picture with a plain background, on the
computer, with BiRefNet lite (the model issue #300 builds on).

The spike runs the ready-made ONNX export at 1024 x 1024 from
https://huggingface.co/onnx-community/BiRefNet_lite-ONNX (revision
de15b22ba131738a16dff04aab8bdf8dc32e3ac1, `onnx/model_fp16.onnx`), the same
weights the app's own export at 768 x 768 comes from.

    python tools/cutout.py model_fp16.onnx out-folder picture.png [picture.png ...]
"""

import sys
import time
from pathlib import Path

import numpy as np
import onnxruntime as ort
from PIL import Image

SIDE = 1024
MEAN = np.array([0.485, 0.456, 0.406], dtype=np.float32)
STD = np.array([0.229, 0.224, 0.225], dtype=np.float32)


def main() -> None:
    model, out, pictures = sys.argv[1], Path(sys.argv[2]), sys.argv[3:]
    out.mkdir(parents=True, exist_ok=True)
    session = ort.InferenceSession(model, providers=["CPUExecutionProvider"])
    feed = session.get_inputs()[0]
    kind = np.float16 if "float16" in feed.type else np.float32
    for picture in pictures:
        image = Image.open(picture).convert("RGB")
        small = np.asarray(image.resize((SIDE, SIDE), Image.BILINEAR), dtype=np.float32) / 255.0
        tensor = ((small - MEAN) / STD).transpose(2, 0, 1)[None].astype(kind)
        started = time.time()
        mask = session.run(None, {feed.name: tensor})[-1]
        seconds = time.time() - started
        mask = 1.0 / (1.0 + np.exp(-mask.astype(np.float32).squeeze()))
        alpha = Image.fromarray((mask * 255).astype(np.uint8)).resize(image.size, Image.BILINEAR)
        cut = image.copy()
        cut.putalpha(alpha)
        target = out / (Path(picture).parent.name + "-" + Path(picture).stem + ".png")
        cut.save(target)
        print(f"{target} {seconds:.1f} s")


if __name__ == "__main__":
    main()
