# Ask Bardo spec

- Status: Proposed. Defaults chosen on 2026-12-03; each slice may revisit its own details before it starts.
- Date: 2026-12-03
- Parent issue: the tracking issue named in *Slices* (a sub-issue of the PRD, #4)
- Builds on: the user guide and the Guide screen (#106), guided tours and their anchors (#105 to #111), the guide site (#112), text jobs at work on the same thing (ADR-0036), a stopped job gives up its request (ADR-0034), costs and budgets, projects (ADR-0047), interface styles (#393, ADR-0053)
- Decision record: ADR-0054 (`docs/adr/0054-a-help-answer-is-written-from-the-guide-and-the-apps-state-and-only-points.md`)

## Goal

Bardo has a guide of some fifty pages, a tour for every place and a hint beside most fields, and a user can still be stuck in front of a button that does nothing. *New product* is disabled while no project is open; the reason is on the screen, in the guide and in a tour, but the user has to know where to look, and what they have in mind ("I want an ad for a product, why can't I create one?") is not what any page is called.

**Ask Bardo** lets the user type the question in their own words. Bardo answers from its own guide and from what the app looks like right now (which screen, whether a project and a video are open, which keys exist), as a few steps, and each step can take the user to the place and light the exact control. The motivating case becomes: *"No project is open, and a product belongs to a project. Open or create one in the project switcher (Show me), or create a global product on Global library › Products (Show me)."*

## Principles

- **From the guide, not from memory.** The answer is written from excerpts of the guide Bardo ships and from facts about the app's state. What the guide does not say, the answer says it does not know, and points at the nearest pages. Every answer lists the guide sections it came from.
- **It teaches and points; it never acts.** An answer is text and links. A link opens a place or lights a control, as a tour does; nothing is created, changed, deleted, sent or paid from an answer.
- **Bardo checks what the model says.** A place, a control or a guide section the answer names is looked up in Bardo's own lists before it is shown. One that does not exist is dropped; one that cannot be used right now says why.
- **Free first.** Typing shows the guide's matching sections at once, with no key and no network. Only *Ask* is paid, its price is shown beside it, and it is recorded in Costs.
- **Facts about the state, never the work.** The model is told where the user is and what exists. It is never sent a key, a script, a prompt, a picture, a clip or a recording.
- **The user's language.** The question, the excerpts and the answer are in the interface language.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Ask Bardo** | The feature: a question about how to do something in Bardo, answered from the guide and the app's state. |
| **Help question** | What the user asked, with the place they asked from and the situation at that moment. Follow-up questions belong to the same **conversation**. |
| **Guide excerpt** | A section of a guide page (or a page's introduction) chosen for a question by the **retrieval**: a ranking computed on the computer, with no model. |
| **Guide map** | Every page's title with its sections' ids and headings: what the guide holds, without its text. |
| **Situation** | Facts about the app when the question was asked: the place, the open project and video, the video's stages and next step, which keys and network accounts exist, jobs that failed. Built by Bardo, as lines of text. |
| **Place catalog** | Every place a link can open (screens, the stages of a video, Settings tabs, Global library tabs), each with its code, its name, what it **needs** (an open project, an open video) and the anchors a pointer can light there. |
| **Help answer** | The model's reply, checked by Bardo: a short lead, **steps**, and **sources**. Or a **question back** when the request is unclear, or a plain statement that the guide does not cover it. |
| **Step** | One thing to do, in a sentence or two, optionally with a **pointer**. |
| **Pointer** | A place and, optionally, one tour anchor in it. *Show me* opens the place and lights the anchor with a one-step card. Written as a link: `bardo:show/<place>/<anchor>`. |
| **Source** | A guide section the answer came from, shown under it as a link into the Guide. |
| **Help model** | The Claude model that answers: a quick, cheap one by default, or the model the rest of Bardo writes with. A profile setting. |

## How a question works

1. The user types in the Guide's field (*Search the guide or ask a question*). As they type, Bardo lists the guide's best matching sections: free, on the computer, in any state of the network.
2. The first row of the list is ***Ask Bardo*** with the estimate (*about US$ 0.002*). Picking it (Enter on the row, or Ctrl+Enter from the field) sends the question. Sending needs a Claude key; without one the row says so and links to Settings › API keys.
3. A **help job** builds the request and asks the help model once. The model receives:
   - the question, and the conversation's earlier messages (the last 6) when it is a follow-up;
   - the **guide excerpts** the retrieval chose (*Retrieval*), each with its page and section id;
   - the **guide map**;
   - the **situation**;
   - the part of the **place catalog** the excerpts and the situation touch: each place's code, name, what it needs and whether that holds now, and its anchors by code and name.
4. The model answers with structured output: an answer with steps, pointers and sources; or a question back; or *not covered*; or *out of scope* (the question is not about using Bardo); or, once per question, a **second look**: up to 6 sections of the map it wants to read, which Bardo adds before asking again. A question is never more than two calls.
5. Bardo checks the answer (*What Bardo checks*), saves it with the question, and shows it: the lead, the numbered steps with *Show me* where a step has a pointer, the sources, and what it cost. A field under it takes a follow-up.
6. *Show me* opens the step's place and lights its anchor (*Pointers*). The answer stays in the Guide under **Your questions**, so the user comes back to it for the next step.

The reply is kept on its job from the moment it is paid for until it is saved (ADR-0036), so closing Bardo or stopping the job never pays for it twice; *Stop* while it is being written gives the request up (ADR-0034). One help job runs at a time per profile.

## Retrieval

`Guide::excerpts(question, place)` ranks the guide's units (every section, and every page's introduction) for a question, with no network and no model:

- words are folded as the Guide's search folds them today (case and accents), a short list of stop words per language is dropped, and a word matches a word that starts with it once it has four letters or more (*produto* finds *produtos*);
- a unit's score grows with each of the question's words it holds, rarer words counting more (as BM25 does), with more weight for a match in the section's heading and in the page's title;
- a unit need not hold every word, unlike today's search;
- the page that explains the place the user asked from, and its sections, get a bonus;
- the result is the best units in order, up to 12 and up to about 6,000 words together, with each page's introduction added once when one of its sections is chosen.

The same ranking gives the free results under the field, so a question typed in full finds pages today's all-words search would miss. A list of test questions in both languages, each with the section that must come in the first five, keeps it honest; the motivating question is one of them.

The guide stays whole inside the app (about 400 KB per language, 415 sections). It is not sent whole: at about 100,000 tokens it would cost and wait far more per question than a dozen sections do, and a cached prompt lasts minutes while questions come hours apart. No embeddings and no index on disk: the guide is small enough to rank in memory at each keystroke.

## The situation

Built in `app` from the state, rendered as lines of text, and tested without a window. It holds:

- the interface language and Bardo's version;
- the place the user asked from: the screen, stage or Settings tab that was on screen before the Guide (or the one under the panel, later);
- the open project, or that none is open; its name and how many channels, videos, products, narrators, characters and templates it has, and how many the Global library has;
- the open video, or that none is; its title, its format and kind (a Short or a long video; an ad, a version in another language, a video outside any project), each stage with its state (`StageState`), and its next step as the Overview words it;
- per provider, whether a key is saved and whether its last test passed; whether the open project has keys of its own;
- per network, whether an account is connected;
- how many jobs are running, and the kind and reason of the last ones that failed;
- whether a budget or the video's spend cap has been reached.

It never holds a key, a script, a narration's words, a prompt, a product's brief or sheet, a file or its path. Names of the user's things (the project, the video) go as data inside tags, and the prompt says they are names, not instructions.

## The place catalog and what a place needs

One list in `app`, built from what the code already knows:

- every `GuidePlace` (screens, stages, Settings tabs, Global library tabs), with its code as guide links write it (`products`, `videos/script`, `settings/keys`, `library/products`) and its name as the navigation shows it;
- what the place **needs**: an open project (the project's places), an open video (the stages), nothing (the Global library, Settings, Costs, Jobs); and whether that holds in the situation;
- its **anchors**: the tour anchors of the place's tours that a pointer can light (parts such as the toolbar or the inspector, and the screen's own controls), each with a code and the title of the tour step that explains it. A place's anchors are the ones its tours already light, so a control worth pointing at is a control a tour covers.

Every anchor gets a stable code (`toolbar`, `inspector`, `project-switcher`, `script-body`), with a test that codes are unique and read back. The command palette of the interface styles (#407) reads the same catalog for *go to any place*.

## What Bardo checks

The answer comes as JSON against a schema: `kind` (`answer`, `question`, `not_covered`, `out_of_scope`, `look`), `reply`, `steps` (each a `text`, a `place` and an `anchor`, empty when it has none), `sources` and `look` (lists of `page#section`).

- A step's place must be a code of the catalog; otherwise the step keeps its text and loses its pointer.
- A step's anchor must be one the catalog lists for that place; otherwise the pointer opens the place and lights nothing.
- A source must be a section of the guide; others are dropped. An `answer` left with no source is shown under a line that says the guide does not confirm it.
- At most 8 steps; a step's text is plain text with bold for names of buttons and fields. Links the model writes inside a text are not followed.
- An answer that does not parse, or that asks for a second look twice, fails the job with a reason; the free results stay on screen.

A pointer is checked again when it is clicked, against the state at that moment: a place that needs an open project while none is open shows the reason instead of opening an empty screen, and offers the pointer to the project switcher.

## Pointers

`bardo:show/<place>/<anchor>` is a new kind of guide link, beside `bardo:go/<place>` and `bardo:tour/<tour>`; the anchor is the last part. The window handles it where it handles the other two:

1. it opens the place, as `bardo:go` does;
2. it lights the anchor with the tours' spotlight and ring, and a card beside it that holds the step's text and *Got it*;
3. unlike a tour, it does not hold the screen: the first click anywhere, or Esc, closes the card, and a click on the lit control does what the control does.

An anchor that is not on screen (a button that only exists once there is an item) falls back as a tour step does: the part that holds it is lit, else the card shows in the middle. A pointer never starts while a tour runs.

Guide pages may use `bardo:show/` links too. The guide's link test accepts them when the place and the anchor exist, and the guide site renders them as it renders `bardo:go/`.

## Without Claude

With no Claude key, no network, or a failed answer, the field still works: the ranked sections are the result, each opening its page at its section. The *Ask Bardo* row says what is missing (*Add a Claude key to ask*, with the link; *Could not reach Claude*, with *Try again*). Nothing about Ask Bardo is needed to read the guide.

## Where it shows

**First, in the Guide.** The Guide screen's search field becomes *Search the guide or ask a question*. Results list as today, with the *Ask Bardo* row first. An answer opens in the content area as a page of its own; the collection gains a group **Your questions** with the saved ones, newest first. The Guide's menu gains **Ask Bardo…**, which opens the Guide with the field focused, and so does **Ctrl+F1** from any screen but the editor. F1 and Shift+F1 do what they do today.

**Then, over any screen.** Once the interface styles give every screen one help button (#399), its menu gains *Ask Bardo*, which opens the **Ask panel**: the same field, results, answer and follow-up in a panel over the current screen, which stays open while the user follows the steps and while a pointer shows, and closes with Esc or its button. In a window under 960 wide it covers the content. The Guide keeps the same conversation and the saved questions.

**In the command palette.** When the palette lands (#407), what the user typed there offers a row *Ask Bardo: "…"* and the guide's matching sections; that slice adds them.

No button is added to the title bar and no entry to the navigation.

## The help model, costs and budgets

- The help model is a profile setting with two values: the **quick** model (`claude-haiku-5-5`, the default) and the **main** one (the model every other text job uses). The text port gains the choice per request; every other job keeps the main model. The setting sits in Settings beside the choice to offer tours, and the *Ask Bardo* row names the model.
- First guesses for the estimate: 10,000 input and 700 output tokens per call. At the built-in rates that is about US$ 0.002 with the quick model and US$ 0.05 with the main one. The row shows the estimate of one call; a second look is recorded as it is billed. The real-key checks refine the guesses.
- The built-in rates gain the quick model's prices. Its prompt is kept under the size at which its rate rises.
- A new cost purpose, **Help**. It is paid with the app's Claude key, never a project's, and recorded with no project and no channel: the question is about Bardo, not about a video. The app's Claude budget asks first when it has been reached, as for any text call. A video's spend cap does not count it.
- The prompt is built in, not a template the user edits: it carries the rules that keep the answer inside the guide, and it changes with the guide, in the same release.

## What is kept

Questions and answers are saved per profile: the question, the place it was asked from, the language, the checked answer, the model and the cost record. The last 50 conversations are kept; older ones go when a new one is saved. *Clear my questions* removes them all. A saved answer shows again without a call; its pointers are checked against the state when clicked, and a pointer whose place or anchor no longer exists after an update is shown as text. Backups carry them with the database; the settings file and project packages do not.

## Privacy

The guide's *Privacy policy* and *Where your data and keys live* pages say what a question sends to Anthropic: the question, excerpts of Bardo's own guide, and the situation as listed above. They say what it never sends. Nothing is sent while the user only types.

## With the interface styles

Ask Bardo lands while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile:

- It builds on the kit and the parts as they are on `main` the day a slice starts, writes no size by hand once the ratchet exists (#396), uses no color outside the tokens and never asks which style is on.
- It touches these shared pieces, which the redesign's inventories expect: the Guide screen, the Guide's menu (the help button's menu after #399), the tour overlay (the pointer), the window's handling of guide links, and one setting in Settings.
- A pointer names an anchor, never a position: a header action or the jobs line that the redesign moves keeps its anchor.
- The Ask panel is an overlay part, the same in every style.
- Its interface slices run between the redesign's slices, never beside one. The slices with no interface (*Slices*, 3 and 4) may run beside them.

Until the layouts retire (#395), every screen change here works in both layouts, in all ten themes and down to the narrow shell (640 × 600); afterwards, in every style.

## Testing

- **Retrieval**: the test questions in both languages, each with the section expected in the first five; folding, stop words and prefixes; the word limit.
- **Situation and catalog**: unit tests in `app` for each fact and for what never appears; every place has a code that reads back; every anchor code is unique, belongs to a place and is lit by one of its tours.
- **Answers**: validation tests (an invented place, an anchor of another place, a missing section, too many steps, a second look asked twice), and the prompt for a fixed question and state compared with a stored one.
- **The adapter**: the quick model's request against the provider's current documentation, with recorded fixtures; no real key in any slice.
- **The job**: a reply kept across a close and a stop, never paid twice; the budget question; the cost recorded under *Help* with no project.
- **Links**: `bardo:show/` in the guide's link test and on the guide site.
- **Real key** (the regression session's real-key checks): twenty questions in each language, the motivating one first, each judged for the right steps, pointers that land and sources that say it; the cost recorded against the estimate; how long an answer takes.
- **Windows** (the regression session's Windows checks): the pointer over every style's shell, Ctrl+F1, the panel.

## Not in this feature

- Doing things for the user: opening a project by name, filling a form, starting a job.
- Advice that is not about using Bardo: what to post, which niche, how to write a hook.
- Answers from the web or from providers' own documentation. The guide's pages about getting keys and connecting networks are the source for those.
- Asking by voice, or about a picture of the screen.
- *What is this?* on a single control (asking from a right click), and a disabled button that offers *Why?*. Both can come later on the same pieces: the catalog, the situation and the pointer.
- Sending questions anywhere to improve the guide. A question the guide did not cover stays on the computer.

## Acceptance

- Typing never sends anything. *Ask* pays at most two calls, the price shown is that of one call, and what is recorded is what was billed.
- With no project open, the motivating question in pt-BR and en-US is answered with the reason and with pointers to the project switcher and to Global library › Products, and both pointers land (real-key check).
- An answer names no place, control or guide section that does not exist; one that cannot be used now says why.
- A question the guide does not cover is answered as not covered, with the nearest pages, not with a guess (real-key check).
- A reply that arrived while the job was stopped or Bardo closed is not lost and not paid again.
- No key, script, prompt, brief or media leaves the computer for a question (unit test of the situation and the prompt).
- Without a Claude key or a network, the field ranks and opens guide sections.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

1. **Ranked guide results.** `Guide::excerpts`, its test questions, and the Guide's field listing ranked sections.
2. **Places and pointers.** The place catalog with what each place needs, anchor codes, `bardo:show/` links in the guide, on the site and in the window, and the pointer.
3. **The help answer.** The situation, the prompt, the answer's schema and what Bardo checks. No network and no interface.
4. **Asking Claude.** The quick model on the text port and in the rates, the help job with its kept reply and second look, the *Help* cost purpose, saved questions (a migration), and the setting. No interface.
5. **Ask Bardo in the Guide.** The *Ask Bardo* row, the answer page, *Your questions*, the menu entry and Ctrl+F1, the setting in Settings, the guide page, the privacy pages.
6. **The Ask panel over any screen** (after #399).

The command palette's row belongs to the palette's own slice (#407).
