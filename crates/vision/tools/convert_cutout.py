"""Download the pinned product-cutout model and turn it into the ONNX file
Bardo downloads on first use (ADR-0070, issue #300).

    python crates/vision/tools/convert_cutout.py OUT_DIR

The weights are checked against their SHA-256 and the upstream code is
checked out at its pinned commit (crates/vision/cutout.toml). The model is
loaded into that code, exported with torch.onnx at a fixed input size and
compared with PyTorch on the test photos. The file takes a normalized
photo (`image`, 1 x 3 x H x W) and gives an alpha (`mask`, 1 x 1 x H x W,
0..1). Its weights are kept as float16 and turned back into float32 when
the model loads, as tools/convert.py does, and the result is compared with
the float32 file. Writes the file the manifest's [[model]] entry lists and
SHA256SUMS, and fails when the file is not the pinned one byte for byte.

BiRefNet's decoder uses deformable convolutions. They are written here
with grid_sample, a kernel tap at a time, which exports to GridSample
(opset 16) and Conv, and are checked against torchvision's own
deform_conv2d.

The exporter folds each batch norm into its convolution with the
processor's own arithmetic, so another machine writes other last bits.
The folding is done here first, one operation at a time in float64, so
that every machine writes the same bytes.
"""

import argparse
import hashlib
import pathlib
import shutil
import subprocess
import sys
import tomllib
import urllib.request

import numpy as np

HERE = pathlib.Path(__file__).resolve().parent
PHOTOS = HERE.parents[2] / "spikes" / "cutout-probe" / "photos"
MANIFEST = tomllib.loads((HERE.parent / "cutout.toml").read_text())
SOURCES = MANIFEST["sources"]
OPSET = 17


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def fetch(entry, cache):
    """The path of a source's download, from the cache when there."""
    url, want = entry["url"], entry["sha256"]
    path = cache / want
    if path.exists() and sha256(path.read_bytes()) == want:
        return path
    print(f"downloading {url}", flush=True)
    req = urllib.request.Request(url, headers={"User-Agent": "bardo-cutout-models"})
    with urllib.request.urlopen(req) as r:
        data = r.read()
    got = sha256(data)
    if got != want:
        sys.exit(f"{url}: SHA-256 {got}, expected {want}")
    path.write_bytes(data)
    return path


def checkout(entry, dest):
    """The upstream model code at a pinned commit; the commit id pins the
    content, as a SHA-256 does for a download."""
    path = dest / entry["commit"]
    head = subprocess.run(["git", "-C", str(path), "rev-parse", "HEAD"], capture_output=True, text=True) if path.exists() else None
    if head is None or head.stdout.strip() != entry["commit"]:
        if path.exists():
            shutil.rmtree(path)
        print(f"cloning {entry['repo']} at {entry['commit']}", flush=True)
        subprocess.run(["git", "clone", "--quiet", "--filter=blob:none", "--no-checkout", entry["repo"], str(path)], check=True)
        subprocess.run(["git", "-C", str(path), "checkout", "--quiet", entry["commit"]], check=True)
    return path


def deform_conv2d_taps(x, offset, weight, bias, padding, mask):
    """torchvision.ops.deform_conv2d for stride 1, dilation 1 and one
    group, a kernel tap at a time: each tap samples the input where the
    offsets send it (bilinear, zero outside, as torchvision does), weighs
    it by the mask and goes through that tap's 1 x 1 convolution."""
    import torch
    import torch.nn.functional as F

    _, _, h, w = x.shape
    _, _, kh, kw = weight.shape
    ph, pw = (padding, padding) if isinstance(padding, int) else padding
    if (h + 2 * ph - kh + 1, w + 2 * pw - kw + 1) != (h, w):
        raise ValueError("deform_conv2d_taps keeps the input's size only")
    ys = torch.arange(h, dtype=x.dtype).view(1, h, 1).expand(1, h, w)
    xs = torch.arange(w, dtype=x.dtype).view(1, 1, w).expand(1, h, w)
    out = None
    for i in range(kh):
        for j in range(kw):
            k = i * kw + j
            py = ys + (i - ph) + offset[:, 2 * k]
            px = xs + (j - pw) + offset[:, 2 * k + 1]
            grid = torch.stack((px * (2.0 / (w - 1)) - 1.0, py * (2.0 / (h - 1)) - 1.0), dim=-1)
            tap = F.grid_sample(x, grid, mode="bilinear", padding_mode="zeros", align_corners=True)
            tap = F.conv2d(tap * mask[:, k : k + 1], weight[:, :, i : i + 1, j : j + 1])
            out = tap if out is None else out + tap
    if bias is not None:
        out = out + bias.view(1, -1, 1, 1)
    return out


def check_taps():
    """The rewrite against torchvision's operator, for the kernel sizes
    BiRefNet uses."""
    import torch
    from torchvision.ops import deform_conv2d

    g = torch.Generator().manual_seed(0)
    worst = 0.0
    for k, p in [(1, 0), (3, 1), (7, 3)]:
        x = torch.randn(1, 8, 20, 28, generator=g)
        offset = torch.randn(1, 2 * k * k, 20, 28, generator=g) * 3
        mask = torch.rand(1, k * k, 20, 28, generator=g) * 2
        weight = torch.randn(5, 8, k, k, generator=g)
        bias = torch.randn(5, generator=g)
        ref = deform_conv2d(x, offset, weight, bias, padding=p, mask=mask)
        got = deform_conv2d_taps(x, offset, weight, bias, p, mask)
        worst = max(worst, float((ref - got).abs().max() / ref.abs().max()))
    print(f"deform_conv2d by taps: max difference from torchvision {worst:.2e} of the range")
    if worst > 1e-4:
        sys.exit("the deform_conv2d rewrite does not match torchvision")


def worst_of(differences, what):
    """The largest of the differences; stops when one is not a number,
    which no comparison with a limit catches."""
    if not all(np.isfinite(d) for d in differences):
        sys.exit(f"{what}: a difference that is not a number")
    return max(differences)


def export(model, entry, out):
    """Exports `model` at the entry's input size and compares the file
    with PyTorch on the test photos: on noise the mask may be empty, which
    any file would match."""
    import onnxruntime as ort
    import torch

    x = sample(*entry["input"])
    with torch.no_grad():
        torch.onnx.export(model, (x,), str(out), input_names=["image"], output_names=["mask"], opset_version=OPSET, dynamo=False)
    session = ort.InferenceSession(str(out), providers=["CPUExecutionProvider"])
    differences, fullest = [], 0.0
    for photo in photo_inputs(entry):
        with torch.no_grad():
            ref = model(torch.from_numpy(photo)).numpy()
        got = session.run(None, {"image": photo})[0]
        if got.shape != (1, 1, *entry["input"]):
            sys.exit(f"{out.name}: output {got.shape}")
        differences.append(float(np.abs(got - ref).max()))
        fullest = max(fullest, float(ref.max()))
    worst = worst_of(differences, out.name)
    print(f"{out.name}: max difference from PyTorch {worst:.2e} on {len(CHECK_PHOTOS)} test photos (the mask runs 0..1)", flush=True)
    if worst > 1e-3:
        sys.exit(f"{out.name} does not match PyTorch")
    if fullest < 0.9:
        sys.exit(f"{out.name}: PyTorch finds nothing in the test photos, so the comparison says nothing")


def sample(h, w):
    import torch

    return torch.randn(1, 3, h, w, generator=torch.Generator().manual_seed(0))


def fold_batch_norm(conv, norm):
    """The weight and bias of `conv` with `norm` folded in. Multiplying,
    dividing and taking a square root each round one way only (IEEE 754),
    so every machine gets the same bits."""
    import torch

    weight, mean = conv.weight.detach().numpy().astype(np.float64), norm.running_mean.numpy().astype(np.float64)
    bias = np.zeros_like(mean) if conv.bias is None else conv.bias.detach().numpy().astype(np.float64)
    scale = norm.weight.detach().numpy().astype(np.float64) / np.sqrt(norm.running_var.numpy().astype(np.float64) + norm.eps)
    moved = (bias - mean) * scale
    folded = moved + norm.bias.detach().numpy().astype(np.float64)
    by_output = scale.reshape(-1, *[1] * (weight.ndim - 1))
    return [torch.nn.Parameter(torch.from_numpy(x.astype(np.float32))) for x in (weight * by_output, folded)]


def fold_batch_norms(model, x):
    """Folds every batch norm that follows a convolution, found by running
    the model once: a norm whose input is a convolution's own output."""
    import torch

    made, pairs, hooks = {}, [], []

    def after_conv(module, _, output):
        made[id(output)] = (module, output)

    def before_norm(module, inputs):
        if (found := made.get(id(inputs[0]))) is not None:
            pairs.append((found[0], module))

    for module in model.modules():
        if isinstance(module, torch.nn.Conv2d):
            hooks.append(module.register_forward_hook(after_conv))
        elif isinstance(module, torch.nn.BatchNorm2d):
            hooks.append(module.register_forward_pre_hook(before_norm))
    with torch.no_grad():
        model(x)
    for hook in hooks:
        hook.remove()
    if len({id(c) for c, _ in pairs}) != len(pairs) or len({id(n) for _, n in pairs}) != len(pairs):
        sys.exit("a convolution or a batch norm is used more than once, so it cannot be folded")
    for conv, norm in pairs:
        conv.weight, conv.bias = fold_batch_norm(conv, norm)
        norm.__class__ = torch.nn.Identity
    print(f"{len(pairs)} batch norms folded into their convolutions")


def birefnet(key, work):
    """Upstream's model with the pinned weights, giving the alpha."""
    import torch
    from safetensors.torch import load_file

    upstream = checkout(SOURCES[key]["code"], work)
    # Upstream picks the task and the backbone by editing config.py, which
    # every module reads on import; a patched copy does the same.
    code = work / f"birefnet-{key}"
    if code.exists():
        shutil.rmtree(code)
    shutil.copytree(upstream, code, ignore=shutil.ignore_patterns(".git"))
    config = (code / "config.py").read_text()
    task_line = "self.task = ['DIS5K', 'COD', 'HRSOD', 'General', 'General-2K', 'Matting'][0]"
    backbone_line = "'dino_v3_b', 'dino_v3_s_plus', 'dino_v3_s',\n        ][3]"
    if config.count(task_line) != 1 or config.count(backbone_line) != 1:
        sys.exit("BiRefNet's config.py is not laid out as at the pinned commit")
    # General use, and the lite model's backbone.
    config = config.replace(task_line, task_line[:-3] + "[3]")
    config = config.replace(backbone_line, backbone_line[:-3] + "[6]")
    (code / "config.py").write_text(config)

    sys.path.insert(0, str(code))
    from models.birefnet import BiRefNet

    net = BiRefNet(bb_pretrained=False)
    if net.config.bb != "swin_v1_t" or net.config.task != "General":
        sys.exit(f"BiRefNet built with {net.config.bb} for {net.config.task}")
    state = {k: v.float() for k, v in load_file(fetch(SOURCES[key], work)).items()}
    net.load_state_dict(state, strict=True)

    class Mask(torch.nn.Module):
        def __init__(self):
            super().__init__()
            self.model = net

        def forward(self, x):
            # The last output is the finest map, as logits.
            return torch.sigmoid(self.model(x)[-1])

    return Mask().eval()


def export_birefnet(entry, work, out):
    import torch

    model = birefnet(entry["from"], work)
    import models.modules.deform_conv as deform_conv

    def by_taps(self, x):
        offset = self.offset_conv(x)
        modulator = 2.0 * torch.sigmoid(self.modulator_conv(x))
        return deform_conv2d_taps(x, offset, self.regular_conv.weight, self.regular_conv.bias, self.padding, modulator)

    photos = [torch.from_numpy(photo) for photo in photo_inputs(entry)]
    with torch.no_grad():
        refs = [model(photo) for photo in photos]
        deform_conv.DeformableConv2d.forward = by_taps
        fold_batch_norms(model, photos[0])
        worst = worst_of([float((model(photo) - ref).abs().max()) for photo, ref in zip(photos, refs)], out.name)
    print(f"{out.name}: deform_conv2d by taps and batch norms folded, max difference from upstream's forward {worst:.2e} on {len(photos)} test photos")
    if worst > 1e-3:
        sys.exit(f"{out.name}: the rewrite changes the mask")
    export(model, entry, out)


def half_weights(path, inputs):
    """Keeps every float32 weight of the model at `path` as float16, with a
    Cast back to float32 in front of the graph: ONNX Runtime folds the
    casts when it loads the model, so it computes in float32 as before.
    Rewrites the file and compares it with the float32 model on each of
    `inputs`."""
    import onnx
    import onnxruntime as ort
    from onnx import TensorProto, helper, numpy_helper

    sess = ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
    refs = [sess.run(None, {"image": x})[0] for x in inputs]
    del sess
    model = onnx.load(str(path))
    graph = model.graph
    inputs_by_name = {i.name for i in graph.input}
    kept, casts, halved = [], [], 0
    for init in graph.initializer:
        if init.data_type != TensorProto.FLOAT or init.name in inputs_by_name:
            kept.append(init)
            continue
        values = numpy_helper.to_array(init)
        if values.size < 16:
            kept.append(init)
            continue
        name = init.name + "__float16"
        kept.append(numpy_helper.from_array(values.astype(np.float16), name))
        casts.append(helper.make_node("Cast", [name], [init.name], to=TensorProto.FLOAT, name=name + "_cast"))
        halved += values.size
    del graph.initializer[:]
    graph.initializer.extend(kept)
    nodes = list(graph.node)
    del graph.node[:]
    graph.node.extend(casts + nodes)
    onnx.checker.check_model(model, full_check=False)
    onnx.save(model, str(path))
    sess = ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
    differences = [np.abs(sess.run(None, {"image": x})[0] - ref) for x, ref in zip(inputs, refs)]
    if not all(np.isfinite(d).all() for d in differences):
        sys.exit(f"{path.name}: float16 weights give a mask that is not a number")
    worst = max(float(d.max()) for d in differences)
    mean = max(float(d.mean()) for d in differences)
    print(f"{path.name}: {halved} weights as float16, difference from float32 on the worst of {len(inputs)} test photos: mean {mean:.2e}, max {worst:.2e} (the mask runs 0..1)", flush=True)
    # An alpha is kept in 8 bits, whose step is 4e-3. Single pixels on a
    # steep edge move more than the mask does; a wrong conversion moves
    # everything. The limits catch a broken file; the numbers printed are
    # what float16 costs each model.
    if mean > 2e-3 or worst > 0.25:
        sys.exit(f"{path.name}: float16 weights change the mask too much")


# The photos every check runs on: an easy one, clear glass twice (where
# the small models are least sure) and a box on black.
CHECK_PHOTOS = ["plain-2", "glass-1", "bottle-3", "box-1"]


def photo_inputs(entry):
    """The test photos as the probe prepares them for this model: what
    the conversions are checked on, since a mask of noise says little."""
    from PIL import Image

    h, w = entry["input"]
    inputs = []
    for name in CHECK_PHOTOS:
        photo = Image.open(PHOTOS / f"{name}.jpg").convert("RGB").resize((w, h), Image.BILINEAR)
        x = np.asarray(photo, dtype=np.float32)
        x = (x / 255.0 - np.array(entry["mean"], dtype=np.float32)) / np.array(entry["std"], dtype=np.float32)
        inputs.append(np.ascontiguousarray(x.transpose(2, 0, 1)[None]))
    return inputs


def main():
    p = argparse.ArgumentParser()
    p.add_argument("out_dir", type=pathlib.Path)
    out = p.parse_args().out_dir
    work = out / ".work"
    work.mkdir(parents=True, exist_ok=True)

    check_taps()
    sums, changed = [], []
    for entry in MANIFEST["model"]:
        path = out / entry["file"]
        export_birefnet(entry, work, path)
        half_weights(path, photo_inputs(entry))
        digest, size = sha256(path.read_bytes()), path.stat().st_size
        sums.append(f"{digest}  {path.name}\n")
        print(f"{digest}  {path.name}  {size} bytes")
        if (digest, size) != (entry["sha256"], entry["size"]):
            changed.append(path.name)
    (out / "SHA256SUMS").write_text("".join(sums))
    # Whoever passes the file on passes its license on.
    for key in sorted({entry["from"] for entry in MANIFEST["model"]}):
        code = MANIFEST["sources"][key]["code"]
        shutil.copy(checkout(code, work) / "LICENSE", out / f"LICENSE-{key}.txt")
    if changed:
        sys.exit(f"not byte for byte what cutout.toml names: {', '.join(changed)}")


if __name__ == "__main__":
    main()
