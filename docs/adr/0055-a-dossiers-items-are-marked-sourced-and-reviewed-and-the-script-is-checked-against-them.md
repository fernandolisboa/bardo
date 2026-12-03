# ADR-0055: A dossier's items are marked, sourced and reviewed, and the script is checked against them

- Status: Accepted
- Date: 2026-12-03
- Issue: #433
- Spec: `docs/spec/dossier.md`
- Builds on: web research behind a port and reviewed before use (ADR-0037), paid calls sent once (ADR-0030), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), the claims check of ad scripts (#276), learned styles' sections added to prompts (ADR-0052)

## Context

A narrated video's script is written from a theme's title and angle and from what the model remembers. For a real topic (a game franchise's history, a space mission, a biography) that gives confident sentences with no source, legends told as history and dates that drift. For fiction it gives a story with no fixed people, places or order. The user asked for a thorough research of the topic, real facts for real ideas, invented facts for fiction, legends where a true story has them, and a review of everything before it is used.

ADR-0037 already answers how Bardo reads the web for a product: a port, Claude's server-side search and fetch, fixed limits per research that hold across one pause, a ceiling shown first, a second call with no tools that writes in a schema, and everything a model wrote waiting for the user. A topic needs more reading than a product page, and its statements are of three kinds that must not be mixed up.

## Decision

1. **A dossier per video project, optional.** It is a stage before Script. A video that never starts one sends exactly what it sends today. Ad projects have none: they have their product's research and sheet.
2. **Every item has a mark: fact, myth or fiction.** A video chooses which marks it uses, at least one, any combination. The mark travels with the item into every prompt, under a fixed line that says how to use it: state as fact; tell as a legend or claim, never as fact; invented for this story. A video that uses facts and fiction together is dramatized, and every post of it says so in its text.
3. **Depth is a number of passes, each one an ADR-0037 research.** Quick is 1 pass, Full 3, Exhaustive 6. A pass keeps ADR-0037's limits (8 searches, 5 pages, 20,000 tokens of any one page), its single continuation after a pause and its ceiling, unchanged. The first pass writes the overview, up to five questions and the media terms; each later pass takes one question (the user's instruction first, then the legends when myths are on, then the first pass's questions) and is told the addresses already read, but not the earlier notes. So a run's ceiling is the sum of its passes' ceilings, every pass costs about the same, and no request of a pass is larger than one ADR-0037 already sends. The default depth is a profile setting, overridden per channel and per run.
4. **Notes are kept per pass; the items are written once.** Each pass's notes go into the job's checkpoint before the next pass starts. A text call with no tools then reads all the notes as quoted material and answers in a fixed schema. It is kept once it parses. A job taken up again never runs a step whose result it holds, and a failed paid step is recorded as billed and not repeated by the queue (ADR-0030, ADR-0037 point 6).
5. **Bardo decides what a source is worth.** Every item from an answer starts *found*. A fact or a myth must name a page its run read, or it is dropped; fiction keeps no source. An item the dossier already holds, in any state, is not added again; a rejected item stays rejected and keeps a later run from bringing it back. Items typed by the user start confirmed. A fact holding a digit asks to be checked against its source and is skipped by *Confirm all*.
6. **Only confirmed items reach a prompt**, through `{{dossier}}` in the Script and Image prompt templates, or added after the prompt under a fixed heading when the template does not place it.
7. **Research again adds and never overwrites**, with an optional instruction as its first focus. The dossier is the job's work (ADR-0036): no second run starts beside it, and items are not edited while it runs.
8. **The script is checked against the items, and the check locks nothing.** A call with no tools ties each statement about the world to the confirmed item that backs it; Bardo marks the unbacked ones and the myths told as facts. The check belongs to the script text and the items it read, as the claims check belongs to its script and brief.
9. **Fiction is written without tools.** The story bible is one text call from the theme, the channel and the confirmed facts and myths; its items are fiction and wait like any other. Fiction people and places can be saved to the World; real people never are.
10. **Real people are shown by role, not likeness.** A person marked fact is a real person. Prompts for models that draw or animate never name one: an image prompt that does is marked and not drawn until the name is gone.

## Consequences

- A Full run's ceiling is about three times a product research's (about US$ 7 at November 2026 prices), while a real run is expected at US$ 2 to 3; the usual cost shown beside the ceiling corrects the guess as runs are recorded. Exhaustive is a deliberate, priced choice.
- Later passes may read a page an earlier pass already read; telling them the addresses makes that rare, and the limits hold either way.
- A model can still write a wrong fact with a real source, or call a fact a myth. That is what the review and the source one click away are for; nothing reaches a script unconfirmed.
- Pages can hold text aimed at a model. As in ADR-0037, the research has only search and fetch, the writing and the check have no tools, and their answers are read only in their schema.
- Showing real people generically costs some likeness in reconstructions. Found pictures under an open licence are the way to show the real person (ADR-0056).
