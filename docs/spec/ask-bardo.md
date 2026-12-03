# Ask Bardo spec

- Status: Proposed. Defaults chosen on 2026-12-03; each slice may revisit its own details before it starts.
- Date: 2026-12-03
- Parent issue: #416 (part of the PRD, #4)
- Builds on: the user guide and the Guide screen (#106), guided tours and their anchors (#105 to #111), the guide site (#112), paid calls are sent once (ADR-0030), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), costs and budgets, projects (ADR-0047), interface styles (#393, ADR-0053)
- Decision record: ADR-0054 (`docs/adr/0054-a-help-answer-is-written-from-the-guide-and-the-apps-state-and-only-points.md`)

## Goal

Bardo has a guide of some fifty pages, a tour for every place and a hint beside most fields, and a user can still be stuck in front of a button that does nothing. *New product* is disabled while no project is open; the reason is on the screen, in the guide and in a tour, but the user has to know where to look, and what they have in mind ("I want an ad for a product, why can't I create one?") is not what any page is called.

**Ask Bardo** lets the user type the question in their own words. Bardo answers from its own guide and from what the app looks like right now (which screen, whether a project and a video are open, which keys exist), as a few steps, and each step can take the user to the place and light the control, or the part of the screen that holds it. The motivating case becomes: *"No project is open, and a product belongs to a project. Open or create one in the project switcher (Show me), or create a global product on Global library › Products (Show me)."*

## Principles

- **From the guide, not from memory.** The answer is written from excerpts of the guide Bardo ships and from facts about the app's state. What the guide does not say, the answer says it does not know, and points at the nearest pages. Every answer lists the guide sections it came from.
- **It teaches and points; it never acts.** An answer is text and links. A link opens a place or lights a control, as a tour does; nothing is created, changed, deleted, sent or paid from an answer.
- **Bardo checks what the model says.** A place, an anchor, a guide section or a button's name the answer gives is looked up in what Bardo sent before it is shown. What is not there is dropped or marked; a place that cannot be used right now says why.
- **Free first, and never paid by accident.** Typing shows the guide's matching sections at once, with no key and no network. Only *Ask* is paid, its price is shown beside it, Enter alone never asks, and what is paid is recorded in Costs.
- **Facts about the state, never the work.** Bardo adds to the question where the user is and what exists. It never adds a key, a script, a prompt, a picture, a clip, a recording, a file path or text that came from a provider or a network.
- **The user's language.** The question, the excerpts and the answer are in the interface language.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Ask Bardo** | The feature: a question about how to do something in Bardo, answered from the guide and the app's state. |
| **Help question** | What the user asked, with the place they asked from and the situation at that moment. A follow-up belongs to the same **conversation**, of at most 10 questions. |
| **Guide excerpt** | A section of a guide page (or a page's introduction) chosen for a question by the **retrieval**: a ranking computed on the computer, with no model. |
| **Guide map** | Every page's title with its sections' ids and headings: what the guide holds, without its text. |
| **Second look** | The model's one chance, per question, to ask for sections of the map it was not given before it answers. |
| **Situation** | Facts about the app when the question was asked: the place, the open project and video, the video's stages and next step, which keys and network accounts exist, the kinds of jobs that failed. Built by Bardo, as lines of text. |
| **Place catalog** | Every place a link can open (screens, the stages of a video, Settings tabs, Global library tabs, and *every screen* for what the window always shows), each with its code, its name, what it **needs** and the anchors a pointer can light there. |
| **Help answer** | The model's reply, checked by Bardo: a short lead, **steps**, and **sources**. Or a **question back** when the request is unclear, a statement that the guide does **not cover** it, or that it is **out of scope** (not about using Bardo). |
| **Step** | One thing to do, in a sentence or two, optionally with a **pointer**. |
| **Pointer** | A place and one anchor in it. *Show me* opens the place and lights the anchor with a one-step card. Written as a link: `bardo:show/<place>#<anchor>`. |
| **Source** | A guide section the answer came from, shown under it as a link into the Guide. |
| **Help model** | The Claude model that answers: a quick, cheap one by default, or the model the rest of Bardo writes with. A profile setting. |

## How a question works

1. The user types in the Guide's field (*Search the guide or ask a question*). As they type, Bardo lists the guide's best matching sections: free, on the computer, in any state of the network. Enter opens the first of them, as today.
2. Above the results, the ***Ask Bardo*** row shows the model and the most the question can cost (*Ask Bardo · quick model · under US$ 0.01*). It is never the row Enter picks: the user asks with Ctrl+Enter, by clicking the row, or by moving onto it with the arrows and pressing Enter. When a saved answer has the same question, it is listed first and costs nothing. Sending needs the app's Claude key; without one the row says so and links to Settings › API keys.
3. A **help job** builds the request and asks the help model. The model receives:
   - the question, with the conversation's earlier questions and answers when it is a follow-up;
   - the **guide excerpts** the retrieval chose (*Retrieval*), each with its page and section id;
   - the **guide map**;
   - the **situation**;
   - the **places sent**: the part of the place catalog the question touches (the places the excerpts' pages explain, the places those excerpts link to, the place the user asked from, the places those stand in for, and *every screen*), each with its code, name, what it needs, whether that holds now, and its anchors by code and name.
4. The model answers with structured output: an answer with steps, pointers and sources; or a question back; or *not covered*; or *out of scope*; or, in the first call only, a **second look**: up to 6 sections of the map (2,000 words at most) that Bardo adds before asking once more. The second call's schema has no second look, so a question is never answered by more than two calls.
5. Bardo checks the answer (*What Bardo checks*), saves it with the question, and shows it: the lead, the numbered steps with *Show me* where a step has a pointer, the sources, and what it cost. *Copy* copies it as text. A field under it takes a follow-up, with its own price.
6. *Show me* opens the step's place and lights its anchor (*Pointers*). The answer stays in the Guide under **Your questions**, and the pointer's card leads back to it.

**The job.** One help job runs at a time per profile; while it runs, *Ask* is disabled and says so. Each paid reply is kept in the job's checkpoint from the moment it arrives: the second look's request, then the answer. A run picked up after a close, and *Try again* after a failed second call, continue from what is kept and never pay for it again (ADR-0036). *Stop* gives the request up (ADR-0034); an answer that had arrived whole is saved all the same, since it is paid for. A refusal, an answer cut at its limit, an answer that does not parse and a lost answer end the job with their reason, are recorded as billed where the provider bills them, and leave the free results on screen. Nothing is sent again by itself (ADR-0030).

**Follow-ups.** A follow-up is a question of its own: its own estimate, its own second look, its own cost. The retrieval ranks it together with the question before it, and the previous answer's sources (at most 6) are sent again first, within the budget, so "and after that?" finds its subject. A question back from the model is a paid reply, saved like an answer; the user's reply to it is a follow-up. After 10 questions the conversation offers *New question*.

## Retrieval

`Guide::excerpts(question, place)` ranks the guide's units (every section, and every page's introduction) for a question, with no network and no model:

- words are folded as the Guide's search folds them today (case and accents), and a short list of stop words per language is dropped;
- two words match when they are the same after a light stemming per language, which covers plurals in both directions (*produto* and *produtos*, *canal* and *canais*, *imagem* and *imagens*, *narração* and *narrações*, *key* and *keys*); the last word being typed also matches as a prefix, so results appear from the first letters as they do today;
- a unit's score grows with each of the question's words it holds, rarer words counting more (as BM25 does), with more weight for a match in the section's heading and in the page's title;
- a unit need not hold every word, unlike today's search;
- the page that explains the place the user asked from, and its sections, get a bonus;
- the result is the best units in order: up to 12 sections and 4,000 words, a page's introduction riding along with the first of its sections (inside the words, outside the 12).

The same ranking gives the free results under the field, so a question typed in full finds pages today's all-words search would miss.

**The gate.** A list of at least 40 test questions per language, a third of them written in words the guide does not use (as the motivating one is), each naming the section that answers it. Every expected section must be among the units sent, and at least four in five among the first five. The list also holds questions the guide does not answer.

The guide stays whole inside the app (about 400 KB per language, 415 sections). It is not sent whole: at about 100,000 tokens it would cost and wait far more per question than a dozen sections do, and a cached prompt lasts minutes while questions come hours apart. No embeddings and no index on disk: the guide is small enough to rank in memory at each keystroke.

## The situation

The window tells `app` what only it knows: the place on screen before the Guide opened (the screen, stage, Settings tab or Global library tab; the Guide keeps it while it is open) and the video that is open. `app` builds the rest from its state, as lines of text, tested without a window:

- the interface language and Bardo's version;
- the place the user asked from;
- the project switcher's state: a project is open, or the user is working outside any project, with every state the switcher can be in told apart; an open project's name and how many channels, videos, products, narrators, characters and templates it has, and how many the Global library has;
- the open video, or that none is; its title, its format and kind (a Short or a long video; an ad, a version in another language, a video outside any project), each stage with its state (`StageState`), and its next step as the Overview words it;
- per provider, whether the app has a key saved; whether the open project has keys of its own;
- per network, whether an account is connected;
- how many jobs are running, and for the last ones that failed their kind and the kind of failure (`JobKind`, `JobFailureKind`), never a failure's detail;
- whether a budget or the video's spend cap has been reached.

It never holds a key, a script, a narration's words, a prompt, a product's brief or sheet, a file or its path, a failure's detail, or anything read from a provider or a network (a test asserts that nothing read from YouTube can enter it). The two names of the user's things (the project, the video) are cut at 80 characters, kept on one line, sent as data inside tags, and the prompt says they are names, not instructions.

The question itself, and the earlier messages of its conversation, are the user's own words and go as typed, after the redaction that removes saved keys from logs has removed them here too.

## The place catalog and what a place needs

One list in `app`:

- every `GuidePlace` (screens, stages, Settings tabs, Global library tabs), with its code as guide links write it (`products`, `videos/script`, `settings/keys`, `library/products`) and its name as the navigation shows it; and **every screen** (`app`), for what the window always shows: the project switcher in the title bar, the navigation, the jobs line;
- what each place **needs**, written per place and covered by a test over every place: an open project, an open video, or nothing; it is not derived from the navigation's groups, since a Settings tab can need a project and the videos of no project need none;
- its **anchors**: the anchors the place's tours light (parts such as the toolbar or the inspector, and the screen's own controls), plus **pointer-only anchors**, which a screen tags for pointers without adding a tour step (*New product* is one). The welcome tour's anchors belong to *every screen*. Each anchor has a stable code with no `/` or `#` in it (`toolbar`, `inspector`, `open-project`, `new-product`) and a name: the title of the first tour step that lights it, or its own for a pointer-only one. A test keeps codes unique, readable back and attached to a place.

The editor's anchors are not pointable in this feature: a pointer to the editor opens it and lights nothing.

The command palette of the interface styles (#407) reads the same catalog for *go to any place*.

## What Bardo checks

The answer comes as JSON against a schema: `kind` (`answer`, `question`, `not_covered`, `out_of_scope`, and in the first call `look`), `reply`, `steps` (each a `text`, a `place` and an `anchor`, empty when it has none), `sources` and `look` (lists of `page#section`).

- A **source** must be a section that was sent for this question (an excerpt, or one added by the second look). Others are dropped. An `answer` left with no source is shown under a line that says the guide does not confirm it. For `not_covered`, the sources are the nearest sections.
- A step's **place** must be one of the places sent; otherwise the step keeps its text and loses its pointer.
- A step's **anchor** must be one the catalog lists for that place; otherwise *Show me* opens the place and lights nothing.
- A **name in bold** (a button, a field, a menu) must occur in the excerpts sent or among the names of the places and anchors sent. One that does not is shown without bold, and the answer carries a line saying it names something the guide does not.
- `reply` and each step's text are plain text with bold; web addresses and links in them are removed. At most 8 steps.
- A `look` names sections of the map; unknown ones are dropped, and one with none left is treated as *not covered*.

The prompt asks for the same things the checks enforce: to take the second look before saying *not covered* when the map has a likelier heading, to put in bold only names copied from the excerpts, and to answer *out of scope* for anything that is not about using Bardo.

A pointer is checked again when it is clicked, against the state at that moment: a place that needs an open project while none is open shows the reason instead of opening an empty screen, and offers the pointer to the project switcher. *Show me* leaves a screen as any navigation does: the screens keep what their forms hold when the user leaves them, so it asks nothing first (#419).

## Pointers

`bardo:show/<place>#<anchor>` is a new kind of guide link, beside `bardo:go/<place>` and `bardo:tour/<tour>`. A pointer always names an anchor; a link that only opens a place is a `bardo:go/`. The window handles it where it handles the other two:

1. it opens the place, as `bardo:go` does (*every screen* opens nothing);
2. it lights the anchor with the tours' spotlight and ring, and a card beside it that holds the step's text, *Got it* and, when it came from an answer, *Back to the answer*;
3. unlike a tour, it does not hold the screen: the first click anywhere in the window, the title bar included, or Esc, closes the card, and a click on the lit control does what the control does, with the card gone before whatever the control opens.

The pointer is kept in `app` beside the tour run, so a screen that shows a tab or a section because a tour step needs it does the same for a pointer. An anchor that is not on screen (a button that only exists once there is an item) falls back as a tour step does: the part that holds it is lit, else the card shows in the middle. A pointer never starts while a tour runs.

Guide pages may use `bardo:show/` links too: the slice that adds the link uses it on the pages of the test questions it serves, starting with *Products*. The guide's link test accepts one when the place and the anchor exist, the guide site renders it as it renders `bardo:go/`, and `docs/guide/README.md` gains the rule.

## Without Claude

With no Claude key, no network, or a failed answer, the field still works: the ranked sections are the result, each opening its page at its section. The *Ask Bardo* row says what is missing (*Add a Claude key to ask*, with the link, and that a project's own key is not used for help; *Could not reach Claude*, with *Try again*). Nothing about Ask Bardo is needed to read the guide.

## Where it shows

**First, in the Guide.** The Guide screen's search field becomes *Search the guide or ask a question*. Results list as today, under the *Ask Bardo* row. An answer opens in the content area as a page of its own; the collection gains a group **Your questions** with the saved ones, newest first. The Guide's menu gains **Ask Bardo…**, which opens the Guide with the field focused, and so does **Ctrl+F1** from any screen but the editor. F1 and Shift+F1 do what they do today. Everything is reachable from the keyboard: the row, the steps' *Show me*, the sources, the follow-up field.

**Then, over any screen.** Once the interface styles give every screen one help button (#399), its menu gains *Ask Bardo*, which opens the **Ask panel**: the same field, results, answer and follow-up in a panel over the current screen, which stays open while the user follows the steps, and closes with Esc or its button. While a pointer shows, and in a window under 960 wide, the panel folds to a bar with the step's number and *Next step*, so it never covers what it points at. The Guide keeps the same conversation and the saved questions.

**In the command palette.** When the palette lands (#407), what the user typed there offers a row *Ask Bardo: "…"* and the guide's matching sections; that slice adds them. The row opens Ask Bardo with the question typed and not sent, since the palette pays for nothing without the confirmation the screen asks.

No button is added to the title bar and no entry to the navigation.

## The help model, costs and budgets

- The help model is a profile setting with two values: the **quick** model (`claude-haiku-5-5`, the default) and the **main** one (the model every other text job uses). The text port gains the model per request; every other job keeps the main model. The setting sits in Settings beside the choice to offer tours, is carried by the settings file like every profile preference, and the *Ask Bardo* row names the model.
- Help asks for the lowest effort the model offers, a new value of the port's effort: the task is reading and pointing. Neither model can answer without some thought, and thought is billed as output.
- **The estimate is computed, not guessed.** Before the row shows a price, Bardo builds the request it would send and counts it (characters to tokens by a factor per language, set from the real-key checks, each character outside ASCII a token of its own), counts the output at the request's own limit (the `max_tokens` the adapter sends, so the bound holds whatever the model writes; the lowest effort keeps that limit small), and does the same for the largest second call the limits allow. The row shows that bound (*under US$ 0.01*, *up to US$ 0.16*); the budget is checked against it; the answer shows what was billed. A test keeps the largest request the limits allow under the size at which the quick model's rate rises.
- First figures, to be refined by the real-key checks: a first call of about 13,000 input tokens (4,000 words of excerpts, the map, the places, the situation) and 1,000 of output, thought included; a second call about a quarter larger. At the built-in rates that is about US$ 0.002 a call with the quick model and US$ 0.07 with the main one.
- The built-in rates gain the quick model's prices. Its request is written against the provider's documentation for that model, which differs from the main model's (the quick model takes no server-side fallback for a refusal).
- A new cost purpose, **Help**, and a new job kind, each with its name in both languages where Costs and Jobs list them. It is paid with the app's Claude key, never a project's, and recorded with no project and no channel: the question is about Bardo, not about a video, and the guide already says work outside a project uses the app's keys. The app's Claude budget asks first when it has been reached, as for any text call. A video's spend cap does not count it.
- The prompt is built in, not a template the user edits, as the claims check's instructions are: it carries the rules that keep the answer inside the guide, and it changes with the guide, in the same release. There is nothing in it for a user to tune: the tone and the language come from the question.

## What is kept

Questions and answers are saved per profile: the question, the place it was asked from, the language, the checked answer, the model, Bardo's version and the cost record. The last 50 conversations are kept; older ones go when a new one is saved. *Delete* removes one conversation and *Clear my questions* all of them.

A saved answer shows again without a call, in the language it was written in. Its pointers are checked against the state when clicked; a pointer or a source whose place, anchor or section no longer exists after an update is shown as text; an answer from an older version of Bardo says so and offers *Ask again*, which is a new, paid question.

Backups carry the questions with the database; the settings file and project packages do not. Question text is never written to the log, which diagnostics can export.

## Privacy

The guide's *Privacy policy* says what a question sends to Anthropic: what the user typed, as typed; excerpts of Bardo's own guide; and the situation as listed above. It says what Bardo never adds. *Where your data and keys live* lists the saved questions with the database. Nothing is sent while the user only types: the ranking runs on the computer, and the only code that reaches the network is the help job, which only *Ask* starts.

This is a use of data the policy did not describe, so the policy's version rises in the slice that first lets a user ask, and Bardo asks to accept it again before using YouTube, as that page promises. That slice checks what waits on the acceptance (scheduled uploads, the background agent) and says so in the release notes.

## With the interface styles

Ask Bardo lands while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile:

- It builds on the kit and the parts as they are on `main` the day a slice starts, writes no size by hand once the ratchet exists (#396), uses no color outside the tokens and never asks which style is on.
- It touches these shared pieces, which the redesign's inventories expect (noted on #399 and #407): the Guide screen, the Guide's menu (the help button's menu after #399), the tour overlay (the pointer), the window's handling of guide links, one setting in Settings, and the names of a job kind and a cost purpose.
- A pointer names an anchor, never a position: a header action or the jobs line that the redesign moves keeps its anchor.
- The Ask panel is an overlay part, the same in every style.
- Its slices that draw something run between the redesign's slices, never beside one. The slices that draw nothing (*Slices*, 2, 4 and 5) may run beside them.

Until the layouts retire (#395), every screen change here works in both layouts, in all ten themes and down to the narrow shell (640 × 600); afterwards, in every style.

## Testing

- **Retrieval**: the gate above in both languages; folding, stemming pairs, stop words, the typed prefix; the limits.
- **Situation and catalog**: unit tests in `app` for each fact and for what never appears (keys, failure details, paths, YouTube data); every place has its needs and a code that reads back; every anchor code is unique and belongs to a place.
- **Answers**: validation tests (an invented place, a place that was not sent, an anchor of another place, a source that was not sent, a bold name the guide does not have, a link inside a text, too many steps, an empty second look), and the prompt for a fixed question and state compared with a stored one.
- **The estimate**: the bound covers the largest two-call question the limits allow; what a fake provider bills never exceeds it.
- **The adapter**: the quick model's request against the provider's current documentation, with recorded fixtures; no real key in any slice.
- **The job**: each reply kept across a close and a stop, never paid twice; *Try again* after a failed second call pays for one call; a refusal and a cut answer end it with their reason; the budget question; the cost recorded under *Help* with no project.
- **Links and pointers**: `bardo:show/` in the guide's link test and on the guide site; the pointer in `app` (opens the place, falls back when the anchor is missing, never during a tour, closed by the next click).
- **Real key** (the regression pass's real-key session): the test questions in each language, the motivating one first, each judged for the right steps, pointers that land and sources that say it; the cost billed against the bound; how long an answer takes; the factor of the estimate.
- **Windows** (the regression pass's Windows session): the pointer over the title bar and over a popover, Ctrl+F1, Ctrl+Enter, the panel.

## Not in this feature

- Doing things for the user: opening a project by name, filling a form, starting a job.
- Advice that is not about using Bardo: what to post, which niche, how to write a hook.
- Answers from the web or from providers' own documentation. The guide's pages about getting keys and connecting networks are the source for those.
- Diagnosing a failed job from its details, and *Ask about this* on a failed job. The situation carries only the kind of failure; the guide's troubleshooting page is the source.
- Asking by voice, or about a picture of the screen.
- *What is this?* on a single control (asking from a right click), and a disabled button that offers *Why?*. Both can come later on the same pieces: the catalog, the situation and the pointer.
- Pointers into the editor.
- Sending questions anywhere to improve the guide. A question the guide did not cover stays on the computer.

## Acceptance

- Typing never sends anything, and Enter alone never asks. *Ask* is answered by at most two calls; what is billed never exceeds the bound shown, and what is recorded is what was billed.
- With no project open, the motivating question in pt-BR and en-US is answered with the reason and with pointers to the project switcher and to Global library › Products, and both pointers land (real-key check).
- Every pointer and source an answer shows was among the places and sections sent for it; a bold name the guide does not have is shown plain and marked; a place that cannot be used now says why.
- A question the guide does not cover is answered as not covered, with the nearest sections, and one that is not about Bardo as out of scope (real-key check).
- A pointer opens its place, lights its anchor or falls back, does not hold the screen, closes on the next click and never starts during a tour.
- A reply that arrived while the job was stopped or Bardo closed is not lost and not paid again; *Try again* after a failed second call pays for one call.
- Bardo adds no key, script, prompt, brief, media, path or provider text to a question, and saved keys are removed from what the user typed (unit tests of the situation and the prompt).
- Without the app's Claude key or a network, the field ranks and opens guide sections, and the row says what is missing.
- A saved answer shows again with no call; the 51st conversation removes the oldest; *Delete* and *Clear my questions* remove what they say.
- Ctrl+F1 and Ctrl+Enter are listed with the keyboard shortcuts, in the app and in the guide.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

1. **#417 Ranked guide results.** `Guide::excerpts` with its gate, the Guide's field listing ranked sections, and the Guide remembering the place it was opened from.
2. **#418 The place catalog.** Every place with what it needs, anchor codes and names, pointer-only anchors, *every screen*. Draws nothing.
3. **#419 Pointers.** `bardo:show/` links in the guide, on the site and in the window; the pointer; its first uses in guide pages. After #418.
4. **#420 The help answer.** The situation, the prompt, the answer's schema, what Bardo checks, the computed estimate. No network; draws nothing. After #417 and #418.
5. **#421 Asking Claude.** The model and the lowest effort on the text port, the quick model in the adapter and the rates, the help job with its checkpoint and second look, the *Help* cost purpose, saved questions (a migration), the help model preference and the settings file. No new screen. After #420.
6. **#422 Ask Bardo in the Guide.** The *Ask Bardo* row, the answer page, *Your questions*, the menu entry, Ctrl+F1 and Ctrl+Enter, the setting in Settings, the guide page, the privacy pages and the policy's version. After #419 and #421.
7. **#423 The Ask panel over any screen.** After #422 and #399.

The command palette's row belongs to the palette's own slice (#407).
