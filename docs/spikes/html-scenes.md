# Spike: free scenes written as HTML (issue #484)

Date: 2026-12-22. Part of #468; the study is [`docs/studies/2026-12-video-styles-and-optional-ai.md`](../studies/2026-12-video-styles-and-optional-ai.md), section *Spike: free scenes written as HTML*.

**Decision: build it, as four issues.** A page written by a text model and filmed by the browser already on the computer makes a picture no design of composed scenes can, for a few seconds of work and, by estimate, 10 to 20 cents. Nineteen of the twenty scenes were usable after at most two corrections. Two conditions come with it:

- **A second look at the frames is part of the feature, not an option.** Only six of the twenty pages were right as first written, and the checks that need no model caught three of the other fourteen.
- **A browser is offered only after it has filmed a test page.** On Windows, Edge, Chrome, Brave and Helium film every scene rightly. Vivaldi cannot be filmed at all, and Opera loses part of a drawing, though all six are built on the same engine.

What this spike could not measure is listed at the end: other text models, a judge other than the writer, and the reference machine.

![The twenty scenes at the end of their five seconds, after corrections. The map (second row, third) is the one that stayed wrong](html-scenes/twenty.jpg)

## What was built

No app code. `spikes/html-scenes-probe/` is a standalone crate with its own workspace and lock file, and forbids `unsafe`. The `HTML scenes spike` workflow (`.github/workflows/html-scenes-spike.yml`) runs it on GitHub's `ubuntu-latest` and `windows-latest` runners, with the pinned ffmpeg sidecar, and uploads frames, clips and numbers.

| Piece | What it does |
| --- | --- |
| `browser.rs` | Finds browsers in their usual places; starts one with no window, on a throwaway profile, with the guards described below |
| `cdp.rs` | Speaks the browser's DevTools protocol over a local WebSocket, blocking, one connection a tab |
| `scene.rs` | Puts Bardo's fonts, the channel's colours and the narration's word times in the page; refuses a page that holds what it was told not to |
| `film.rs`, `faults.js` | Holds the page's clock, takes each frame, pipes them to ffmpeg; checks the layout for faults |
| `hostile.rs` | Pages that try fifteen ways to reach the network, a file, or never finish drawing |
| `scenes/` | What the model is told (`contract.md`), the twenty briefs, each page as first written and as corrected |

Run it from the repository root after `cargo xtask fetch-ffmpeg`: `cargo run --release --manifest-path spikes/html-scenes-probe/Cargo.toml -- clips --browser PATH --ffmpeg .ffmpeg/bin/ffmpeg --out out`.

## The clock

The page moves with CSS animations only. Once its fonts are loaded, every animation is paused and kept in a list (`document.getAnimations()`); for each frame, each one's `currentTime` is set to the frame's time and `Page.captureScreenshot` takes the picture. This works with the page's own scripts turned off, and in any browser that speaks the protocol. The engine's own frame-by-frame mode (`HeadlessExperimental.beginFrame`) was not used: it needs a build and flags ordinary browsers do not have.

The narration's words reach the page as CSS variables: `--w0`, `--w1` and so on hold the second each word starts, so *enters on the word* is `animation-delay: var(--w4)`.

## Browsers

Workflow run 51090596698, Windows Server runner, each browser as its installer or the runner left it:

| Browser | Engine | Films the twenty scenes | Notes |
| --- | --- | --- | --- |
| Edge | 159 | yes | On every Windows computer: the default |
| Chrome | 159 | yes | |
| Brave | 159 | yes | |
| Helium | 159 | yes, on a second try | Gives up the first page opened after it starts (`net::ERR_ABORTED`); opened again, it films, and its frames are Edge's to the byte |
| Opera | 159 | **not to be trusted** | Nineteen scenes right. In the twentieth, a red cell whose outline changes shape vanishes: see the picture below. It came out right in one run and wrong in the next |
| Vivaldi | 156 | **no** | Its window is itself a page of an extension. With no window, a new tab is made but never answers. Playwright hangs on it the same way (tried on Linux) |

The first start of a browser took from under a second to 34 s on a fresh runner; later ones about 0.3 s.

![The same page at 4.9 s: Edge, left; Opera, right, without the cell](html-scenes/opera.jpg)

On Linux, Chrome, Edge and Chromium 159 all film. Ubuntu lets only programs it knows open a browser's sandbox, so Edge and Chromium abort at start until that is allowed; Bardo is a Windows app, and this is written down only for whoever runs the spike.

**What a browser must do to be offered:** start with `--headless=new` on a profile of Bardo's, write the port it listens on, open a tab that answers, and film a small test page whose pixels Bardo checks: the page has text in Bardo's fonts and a path that changes shape. Settings runs that test when a browser is found or its path is given, and says which step failed. The test is the rule; since Opera's fault comes and goes, Opera is also left out by name until a later version is measured.

## The same frames?

**To the eye, yes, between runs, systems and the four browsers to be offered. Byte for byte, no.**

| Compared | Stills identical | Largest difference |
| --- | --- | --- |
| Edge and Helium, Windows | 120 of 120 | none |
| Edge and Brave, Windows | 119 of 120 | under 0.001% of pixels by more than 10% of their range |
| Edge and Chrome, Windows | 118 of 120 | the same |
| Edge and Chrome, Linux | 119 of 120 | the same |
| Edge and Opera, Windows | 115 of 120 | 3.65% of pixels: the lost cell |
| Edge on Linux and on Windows | 4 of 120 | 0.504% of pixels, at the edges of letters: each system draws glyphs its own way |

The clips of all twenty scenes, filmed on both systems, agree frame by frame: across 3,000 frames, at a quarter of the size, the worst frame has 0.15% of its pixels apart by more than 10%.

So a clip is reproducible for the person watching it, but a test cannot store its frames and compare bytes, as composed scenes can. A test of this feature compares pictures with a tolerance.

**The clock may leap.** Five scenes were filmed whole in order and then again in leaps of 67 frames. In Edge, Chrome, Brave and Helium none of the 750 frames changed to the eye (over 0.1% of pixels); in Opera 25 did, all in the scene above. A few frames do change by a hair with the order they are taken in, so a clip is always filmed in order. Animations start paused, by a style the filmer adds: one that ran while the page loaded could end before it was held and be missing, or be measured before the fonts were in.

**A browser stops answering now and then.** In the earlier runs of this spike it happened twice: a picture asked of one of two tabs, on Linux, and a page opened in Edge, on Windows, both unanswered after 20 s. Since then each tab has a window of its own, an unanswered picture is asked for again after 5 s, and a clip is filmed again in a new browser if that fails. The last run, on both systems, needed neither. The cause was not found, so the filmer must have a deadline on every call and start again by itself.

## Time per clip

Five seconds, 150 frames, four virtual processors (Windows: AMD EPYC 7763; Linux: Intel Xeon 6975P-C), Edge, encoding with OpenH264 at 8 Mbit/s included. Seconds:

| Scene | One tab | Two tabs | Four tabs |
| --- | --- | --- | --- |
| `01-tides`, 1080 × 1920, Windows | 9.3 | 6.3 | 5.6 |
| `03-decision`, 1920 × 1080, Windows | 8.7 | 5.9 | 5.3 |
| `01-tides`, 1080 × 1920, Linux | 8.0 | 4.8 | 3.8 |
| `03-decision`, 1920 × 1080, Linux | 7.8 | 4.4 | 3.4 |

Frames are dealt out among tabs of one browser. JPEG at quality 95 and PNG take the same time within the noise; JPEG is what the clips use.

Over all twenty scenes on Windows with four tabs, a vertical clip took 4.9 to 7.3 s (mean 5.8) and a landscape one 5.1 to 5.5 s (mean 5.3): about as long as it plays. An earlier run on a newer processor (Intel Xeon 6973P-C) averaged 5.3 and 4.9 s. A composed scene takes about 1.3 s for four seconds on the same kind of runner, so this is three to four times slower for each second of video, and still a job that ends before anyone waits for it. No graphics card is used.

**The reference machine was not measured**: nothing of a spike runs there. The filmer's slice carries a check that times a clip there.

## How often the page is right

The twenty scenes are the kind of thing narration asks for and the six designs do not draw: an iceberg, a decision tree, tides, a piston, a family tree, a chess fork, a scam in a chat. Nine are vertical, eleven landscape; eight are in Portuguese, twelve in English.

They were written by Claude Opus 5.6 from `contract.md` and the brief, all twenty before any was rendered. Then the model looked at six frames of each and either accepted it or corrected it, at most twice.

| Corrections | Scenes | Which |
| --- | --- | --- |
| none | 6 | iceberg, cosmic year, family tree, newspaper, sickle cell, chess fork |
| one | 11 | tides, decision, coffee, scam chat, streak, interest, ocean depth, terminal, Venn, password, noise |
| two | 2 | earth layers, piston |
| still wrong after two | 1 | Silk Road |

What was wrong at first, in the fourteen:

- **The drawing said something false** (interest, coffee, piston, Silk Road). Compound interest ran below simple interest for the first years; a cup's layers did not match the prices beside them; a piston had no crank. A viewer who knows the subject sees it at once, and no layout check can.
- **Something missed its place** (tides, decision, streak, earth layers, terminal, password, ocean depth): a label out of the room, a box off its line, a padlock's shackle cut.
- **Empty at the start or late at the end** (Venn, noise, scam chat): up to 1.4 s with nothing on screen.

![Left, as first written; right, corrected. Above, compound interest no longer starts below simple interest. Below, the piston has its crank](html-scenes/corrected.jpg)

**The map never came right.** A coastline drawn from memory is wrong in ways a second look sees and cannot mend. The contract should refuse maps, and say so to the planner, until there is real map data to draw from.

**The checks that need no model** read the page's layout once it has settled: text outside the room, text over text, text under the smallest size, animations that end too late, a typeface that is not Bardo's. They found the faults of three scenes (tides, scam chat, noise). They cost nothing and stay, as the first filter before the look. They do not see text a style writes (`content`), as the password scene's counter does.

Three lines the contract should gain, from what went wrong: something is on screen by 0.5 s; what is drawn beside a number is in proportion to it; no maps, flags or likenesses from memory.

**These counts are kinder than a user will be.** The writer judged its own pages, one session did both, and the briefs were its own. The feature should expect a share of scenes the user sends back, as with any drawn scene.

## What it costs

**This spike spent nothing**: no provider key was used. The figures here are an estimate from sizes, at Claude Opus 5.6's price of $4 a million tokens in and $20 out.

A page is about 2,400 characters, near a thousand tokens; the contract and brief are under a thousand. What weighs is the model's thinking and the frames: six frames in one look are about ten thousand tokens in. A page with one look comes to **$0.10 to $0.20**, a second correction adds about as much as the first. Filming is free. A drawn scene that is then animated usually costs more than that; a still picture costs less, so a free scene is worth it where the scene must move or must be exact, not as the default.

## What a page can reach

A page is written by a model from a script that may quote anything, so it is treated as hostile. Fifteen ways out were tried, each against a listener of its own on the same computer: pictures, style sheets, fonts, frames, prefetching, moving to another page, and four from scripts.

| Guard | Got out, Edge, Chrome, Opera | Got out, Brave, Helium |
| --- | --- | --- |
| none | 15 of 15 | 14, 13 |
| scripts turned off, alone | 10 or 11 | 10 |
| every request intercepted, alone | 5 or 6 | 1 |
| content policy, alone | 2 | 0 |
| no network in the browser, alone | 0 | 0 |
| all four | 0 | 0 |

The middle rows move by one or two between runs, as a slow request misses the listener's patience; the last two never moved. WebRTC was not among the fifteen: it needs scripts, which are off.

Interception, which looks sufficient, is not: WebSockets, early connections and a frame go around it. The guard that holds is starting the browser with names that resolve to nothing and a proxy that does not exist. **All four are kept**, so that a flag a future version drops does not open the door.

Files: a page served from an `https` address of Bardo's own making cannot show a picture from the disk, with or without the guards. The page is never written to disk or opened as `file://`.

Also denied, or needed:

- **Time.** A page too heavy to draw is given up after 5 s without an answer, and the browser ended with it; the job says so.
- **The user's browser.** A throwaway profile, never the user's own: no history, no accounts, no extensions, and a browser already open is left alone.
- **What the page may hold.** No script, no address, no `url()` but to its own shapes, checked in the text before the browser sees it. The probe searches for words, which a page can be written around; the filmer must read the page and allow only the elements, attributes and CSS it knows. A page that waits for a word the narration does not have is refused too, since its element would show from the start.
- **The sandbox** stays on. If a browser cannot start with it, that browser is not offered.
- **The door Bardo opens.** The protocol listens on a port of `127.0.0.1` picked at random while a clip is filmed. Another program of the same user could speak to it, but would find an empty profile with no network.

## Fonts

The page uses the typefaces Bardo ships (Anton, Poppins, Barlow, JetBrains Mono), given inside the page as data. After filming, the browser is asked which font drew each piece of text: in all twenty scenes, in every browser that films, none came from the system. Barlow and JetBrains Mono ship in the `ui` crate today; the filmer needs them beside Anton and Poppins in `bardo-media`.

## What to build

One spec and three slices, under #468:

1. **Spec and ADR** (docs only). What a free scene is beside a composed one; the contract; the browser test; what is stored (the page, with the clip made from it), what travels in a package, where a scene that failed twice goes (a drawn scene, with its prompt).
2. **The filmer** in `bardo-media`: finding browsers, the test page, the guards, the clock, frames to the sidecar, the checks that need no model. No screen, nothing paid.
3. **Writing and correcting** with the text provider: the request, the look at six frames, up to two corrections, the estimate, each call sent once and checkpointed (ADR-0030).
4. **On screen**: the kind of scene in the Scenes stage, a note to correct it in the user's words, and the browser in Settings.

It comes after the planner proposes composed scenes (#474), because the planner must first try a design, which is free, exact and faster to make, and offer a page only where none fits.

**The writer's choice belongs to the step.** The user already picks who does each kind of AI work (ADR-0061), and this one should be a kind of its own beside writing: the rate above belongs to one model, and the step needs a model that also reads pictures.

## What was not measured

- **Other text models.** Comparing OpenAI's and Google's models on the same twenty briefs needs paid keys. It is a named check with the third slice: the contract and the briefs in `scenes/` are ready for it.
- **A judge other than the writer**, for the reason given above.
- **The reference machine.**
