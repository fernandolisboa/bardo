# ADR-0054: A help answer is written from the guide and the app's state, and only points

- Status: Accepted
- Date: 2026-12-03
- Spec: `docs/spec/ask-bardo.md`
- Builds on: ADR-0034 (a stopped job gives up its request), ADR-0036 (text jobs at work on the same thing), ADR-0047 (projects own their work), ADR-0053 (interface styles)

## Context

The guide, the tours and the hints explain every place, and a user can still be stuck: the explanation exists, but under a name the user does not have, and it does not know what their app looks like at that moment. A product cannot be created while no project is open; the user who thinks "I want an ad for my product" finds neither the reason nor the way round it.

A model can bridge the user's words and the guide's. Five choices shape that: what the model reads, what it learns about the user's app, what its answer may do, which model answers and who pays, and where the question is asked while the interface is being redrawn.

## Decision

1. **The answer is written from excerpts of the guide Bardo ships, chosen on the computer.** A ranking with no model picks up to a dozen sections for a question; the model also gets the guide's map (titles and headings) and may ask once for sections it was not given. The same ranking is the free result under the field and the whole feature when there is no key or no network. The guide is not sent whole, not embedded and not indexed on disk.
2. **The model is told facts about the app's state, never the user's work.** A situation built in `app` says where the user is, whether a project and a video are open, the stages' states, which keys and accounts exist and which jobs failed. Keys, scripts, prompts, briefs and media never go.
3. **The answer is structured, and Bardo checks it.** Steps, pointers and sources come as JSON. A place must be in the place catalog, an anchor must be one of that place's tour anchors, a source must be a section of the guide; what is not is dropped. A place that needs an open project or video says so when it does not hold.
4. **An answer only points.** A pointer is a link, `bardo:show/<place>/<anchor>`, that opens a place and lights a tour anchor with a one-step card. Nothing is created, changed or paid from an answer, and no model output is run.
5. **Pointers reuse the tour registry.** No new way to find a control on screen: the anchors the tours light, with stable codes. A control worth pointing at is a control a tour covers.
6. **A question is a text job with its own, quick model.** The text port gains a model choice per request; help defaults to the quick model and may use the main one. It is paid with the app's key, recorded under a *Help* cost purpose with no project, estimated before it is sent, and its reply is kept on the job until saved.
7. **The prompt is built in.** It is not a template kind: it holds the rules that keep the answer inside the guide and changes with the guide in the same release.
8. **It is asked where help lives.** In the Guide and its menu first; in the help button's menu and a panel over any screen once the interface styles bring that button; in the command palette when it lands. No title bar button and no navigation entry.

## Alternatives considered

- **The whole guide in a cached prompt.** About 100,000 tokens per language: many times the cost and the wait of a dozen sections on a first question, and a cache that lasts minutes while questions come hours apart. It also leaves nothing to show without a key.
- **Embeddings.** Better at synonyms than a lexical ranking, at the price of a second provider or a model on the computer and an index to keep in step with the guide. The map and the second look cover the same gap with what Bardo already has.
- **A model with tools that reads pages as it goes.** The number of calls, and so the price, would not be known before sending.
- **Letting the answer act** (open the project, fill the form). Against *AI-assisted, not automatic*, and it would turn a checked answer into something that must be trusted.
- **A user-editable template.** Editing it could remove the rules that keep the answer honest, and it would go stale as the guide changes.

## Consequences

- An answer is as good as the guide. A question the guide cannot answer shows as *not covered*, which is a gap to close in the guide, where every user gets it.
- The rule that every screen change updates its guide page and its tour now also feeds the answers and the pointers; a control with no tour step cannot be pointed at.
- The text port and the rates know a second Claude model. Other jobs are untouched, and a later feature may ask for the quick model the same way.
- The place catalog becomes the one list of where a link can go and what a place needs; the command palette reads it too.
- A lexical ranking will miss some questions asked in words the guide never uses. The test questions, the map and the second look bound that; embeddings stay possible later behind the same function.
