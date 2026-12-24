# ADR-0066: A custom scene is code a text model writes, checked on its frames and run behind guards

- Status: Accepted
- Date: 2026-12-22
- Issue: #739 (tracking #468)
- Spec: `docs/spec/custom-scenes.md`
- Spike: #484 (`docs/spikes/html-scenes.md`)
- Amends: ADR-0057 (point 3: the reserved design `free` is never used), ADR-0061 (points 1 and 2: *Scene writing* is a kind of work of its own)
- Amended by: ADR-0067 (point 8: 3D scenes take the design as it is; the wall they need); #788 (points 2 and 7: the frame checks may have a model of their own, ADR-0061 point 13)
- Builds on: word timings (ADR-0020), paid calls sent once (ADR-0030), localized versions (ADR-0023), an ad's product never drawn by a model (ADR-0040), project packages (ADR-0048), the dossier (ADR-0055), run ahead (ADR-0058)

## Context

Six designs of composed scenes cover numbers, lists, timelines and quotations. Much of what a narration explains has no design and never will: a machine, a process, a tree of choices. ADR-0057 drew such pictures from typed data because code a model writes cannot be trusted, either to be right or to be harmless.

The spike measured both. A page of HTML and CSS written by a text model and filmed by the user's own browser was usable in 19 of 20 scenes after at most two corrections, but in only 6 as first written, and most faults were ones only a picture shows. Fifteen ways out of a page were tried; request interception, which looks enough, let some through, and a browser with no network let none.

A second maker of the same shape waits behind this one: Blender, driven by a script a model writes (#733). It fails the same way: the code runs, the picture is wrong.

## Decision

1. **A scene kind of its own, *custom*.** The text model writes one page for one scene; a browser on the computer films it; the scene shows the clip. It is not a design of a composition, so ADR-0057 stands whole: a composition is typed data Bardo draws, and it is free. A custom scene is paid once, when it is written. It is offered in every video but an ad, never goes to an image or video model, and comes after a design: the planner may propose one only where no design fits and only when the user turned that on, which no channel starts with.
2. **The model sees what it made before the user does.** Every writing includes a frame check: a model that reads pictures gets frames of the scene and what Bardo's own checks found, and accepts or corrects. At most two corrections and at most four answered calls. *Amended 2026-12-24 (#788):* the model that checks is the writer unless *AI checks* names another (ADR-0061, point 13). Another one judges only and answers what is wrong; the writer then corrects, in a call of its own that carries the findings as data. The limits stay two corrections and three frame checks, so the most answered calls become six. A checker that cannot answer stops the scene with the code paid for kept, and nobody judges in its place. Code that cannot be drawn costs a correction as one that is refused does; a browser that cannot run costs nothing. After that nothing more is spent: the scene goes back to the kind it was, and the attempt is kept for the user to use, to change or to drop.
3. **The code is kept and the clip is made from it.** New word timings, or new colours, make the clip again for free. A change the user asks for in their own words starts from the kept code. The clip travels too, so a scene plays where it cannot be made.
4. **The page is hostile and more than one thing holds it.** Bardo parses it, allows only the elements, attributes and CSS it knows, and gives the browser its own rewriting of what it parsed. The browser has no network, every request is refused, a content policy applies and scripts are off, all four always; its sandbox stays on; its profile is empty and thrown away. The network guard is tried on each browser before it is offered, since a browser ignores a flag it does not know in silence.
5. **Any browser that films a test page, and only those.** Nothing is bundled. Edge comes first because Windows has it. A browser that fails is refused with the step that failed, and is tested again when its version changes. Opera is left out by name, since its fault comes and goes.
6. **Numbers on a page are held to the script and the dossier** by reading its text, with the flags of the value check. That a drawing is true is judged by the frame check and the user, and Bardo says so.
7. **Who writes is a choice of its own**, *Same as text* until changed. ADR-0061 set aside a choice per task for want of a need: here the rate of right scenes belongs to the model, and the work needs one that reads pictures. *Amended 2026-12-24 (#788):* it chooses who writes and who corrects. *Same as the writer* under *AI checks* means this model, and the scene keeps who wrote its code and who checked it.
8. **One design for every scene made from code.** The writing with its corrections, the frame check, the record that makes each call paid once, the stored code, the fingerprint and the change note know nothing of pages. 3D scenes take them as they are. The wall is not shared: a browser brings a sandbox, and Blender needs one from the operating system.

## Consequences

- A video can show things no design and no drawing model shows, on the narration's words, for about 30 US cents a scene by estimate; the real-key check of #741 replaces the estimate. With a checker of its own, about 40, or less when the checker is cheaper.
- Bardo runs code a model wrote, for the first time. The reading, the guards and their tests on Windows are part of the feature and are never relaxed for a page that would pass otherwise.
- The judge of a page is its writer, unless the user names a checker. The spike's rate is the best case, some scenes will be wrong in ways the model does not see, and the user's eyes stay the last check. A second model as judge may catch more; nothing measured says so yet, it costs a call for each correction, and so it is the user's choice and not the default (#788).
- The feature depends on programs Bardo does not ship or control. An update may break one; the test finds it before a scene is made, and clips already made do not change.
- `bardo-media` gains an HTML parser, a CSS parser and a small client of the browser's protocol, the Job Object that `bardo-ai` uses for plan runs, and the two text typefaces that ship in `ui`.
- The browser is driven over pipes it inherits, so no port is open while a job films (settled by #740; a port would have let any program on the computer drive the browser and read files through it). There is no limit on the browser's memory: safe code can set none that stops it.
- Frames are not the same to the byte between systems, so tests compare with a tolerance.
- `is_undrawn` no longer implies *free*; the estimates get a predicate of their own.
- A page is laid out in pixels and in one language: another shape needs a new writing, and a version in another language a change.

## Alternatives considered

- **More designs instead.** They stay the first choice and grow as needs repeat. They cannot cover what is asked once.
- **A design `free` inside compositions**, as reserved: dropped. It would make *composed* sometimes paid, sometimes code, and break what ADR-0057 promises of every composition.
- **Accepting the first page, with the frame check as an option**: dropped. Fourteen of twenty were wrong.
- **Correcting until right**: dropped. The one scene two corrections did not fix (a map from memory) would not have been fixed by ten, and the bill would have no end.
- **Drawing the scene by itself after a failure**: dropped. It would spend on something the user did not ask for at that moment; the scene waits as any scene to draw.
- **The scene chat for changes**: dropped here. It exists to choose between ways of editing with different prices; this has one.
- **Searching the page for forbidden words**, as the spike's probe does: dropped. A page can be written around a search.
- **A bundled browser or an engine in Rust**: dropped. The first adds some hundred megabytes and its security updates to Bardo's care; none of the second draws all that these pages use.
- **Animation code in Python (Manim)**: set aside by the study.
