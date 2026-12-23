# ADR-0070: A product is cut out of its photo on the computer, by a model downloaded on first use

- Status: Accepted
- Date: 2026-12-23
- Spike: issue #277, findings in `docs/spikes/product-cutout.md`
- Builds on: ADR-0024 (local vision models through ONNX Runtime), ADR-0041 (the look of a product shot)

## Context

A product shot looks best when the product stands free of its photo's background, and few users have a photo with transparency. ADR-0041 gave such a photo a layout of its own and left the cutting out. The spike compared seven models on 25 product photos: BiRefNet lite cuts a product that is alone on a plain ground well, fails on one held in a hand or among other things, and its mask looks as sure when it is wrong as when it is right.

## Decision

1. **One model: BiRefNet lite, general use, at 768 × 768**, weights in 16-bit floats. Code and weights are MIT. No second model as a second opinion, no matting weights, no paid remover, and never RMBG, whose license forbids commercial use.
2. **Its deformable convolutions are rewritten at conversion** as a sum of ordinary samplings with the same result, so the file needs no operator of its own: the spike's runtime had no CPU kernel for DeformConv, newer ones do, and what DirectML does with it is unknown. The rewrite costs about a third more time and runs everywhere. `crates/vision/tools/convert_cutout.py` does it from the source and the upstream commit `crates/vision/cutout.toml` pins, and checks the result against PyTorch.
3. **Downloaded on first use, not bundled.** It is about 90 MB that only users who make ads need. The file is an asset of Bardo's own `cutout-models-<n>` release, pinned by SHA-256 and size in `cutout.toml`. The `cutout-models` workflow converts it on a runner, refuses a file that is not the pinned one byte for byte, and publishes the release from main. It runs on a pull request too, without the release, so a pin nobody can make again does not merge. The app writes the download beside its final name, checks it, and only then puts it in place under its local data; a failed or cancelled download leaves nothing. The file is checked again before each use, so a damaged one is downloaded again.
4. **A local job with its own rules.** On the CPU, with the memory arena off, the session made for one photo and dropped after it. It does not start with less than 1.4 billion bytes of memory free (1.3 GB as the screen counts; the cut took 1.24 GiB at its peak), and says so. A cut and a take's analysis exclude each other: a cut asked for meanwhile waits its turn. DirectML is not used until checks `S2.16` to `S2.19` say it is faster and gives the same picture.
5. **The cutout is the photo's own pixels.** The mask becomes the alpha of the photo, read upright and at most 2048 pixels on its longer side. The alpha is shrunk by a width that follows the photo's size, to drop the line of old background. Nothing is redrawn, and the user's file is never changed: the cutout is a picture beside it (`product_image.cutout`).
6. **Never used without being seen and kept.** A new cutout waits in a table of its own (`product_cutout`) and is shown over a backdrop beside the card. A guard reads the mask and suggests the card, with its reasons, when it covers almost nothing or nearly everything, runs to the edge, is much undecided or is in three pieces or more. The user may overrule it, since only an eye can tell a wrong mask that looks sure.
7. **Only what is composed uses it.** Product shots and the end card take it as they take any photo with transparency; a scene set to the card shows the photo. A generator's reference stays the user's own photo.

## Consequences

- The installer does not grow, and the first cut needs the internet. A release that has not been published yet, or GitHub out of reach, fails the job with a reason; the card always works.
- A new model or export is a new `cutout-models-<n>` release and pin. A release that exists is never replaced, so older versions of Bardo keep theirs.
- Copies of a product in the same database, backups and packages of a project carry the cutout. A product saved to a file does not: the photo is there and can be cut again.
- A mask cannot be corrected by hand. The answer to a wrong cutout is the card, or another photo.
- A second window of Bardo keeps its own queue, so a cut in one and an analysis in the other can run together. Each looks at the free memory first, which is what then holds one of them back.
- Highlights and look framing run small models and are not kept apart from a cut.
