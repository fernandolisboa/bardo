---
id: motion-guide-settings
title: Motion guides
group: reference
place: settings/motion-guides
tour: motion-guide-settings
---

# Motion guides

A motion guide is a plain moving sketch of a scene: flat shapes, a light and a camera, drawn from a short description and sent with the scene's clip request so the clip model follows its movement and framing. [Settings › Motion guides](bardo:go/settings/motion-guides) holds which renderers draw guides and which one draws by default. Drawing a guide is free: it runs on this computer and needs no key. A scene makes its guide under [Motion guide](clips.md#motion-guide). [Show me around](bardo:tour/motion-guide-settings).

<a id="renderers"></a>
## The renderers

Both renderers read the same guide and draw the same frames where both can; they differ in what they can draw.

- **Motion guide (Rust)**: Bardo's own port. Draws any frame size, on the graphics card, or on the processor when there is none.
- **Motion guide (C++)**: the reference engine as it is. Draws 1920 × 1080 only, so it suits landscape videos.

**Offer this renderer** turns each one on or off; each shows **On** or **Off** beside its name. A renderer that this copy of Bardo does not have reads **Not on this computer**: no guide can be drawn with it, and no other renderer stands in for it. Both start on.

With both off, motion guides are not offered anywhere, and the page says so.

<a id="default"></a>
## The default renderer

**Default renderer** draws every guide unless you pick another for it: **Rust**, **C++** or **Ask each time**. **Ask each time** is offered only with both renderers on. Rust is the default until you change it. Turning off the default's renderer makes the one still on the default, and the page shows it at once; turning it back on does not make it the default again. If this copy of Bardo does not have the default renderer, a notice under **Default renderer** says so: guides drawn with it fail until you pick another, and none stands in by itself.

A video can have its own default among the renderers that are on, under [Models](projects.md#models) in its settings.

The renderers and the default travel in the [settings file](backup.md#settings-file) and in every backup.
