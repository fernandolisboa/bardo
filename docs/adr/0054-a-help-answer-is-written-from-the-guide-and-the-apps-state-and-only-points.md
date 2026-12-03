# ADR-0054: A help answer is written from the guide and the app's state, and only points

- Status: Accepted
- Date: 2026-12-03
- Issue: #416 (slices #417 to #423)
- Spec: `docs/spec/ask-bardo.md`
- Builds on: ADR-0030 (paid calls are sent once), ADR-0034 (a stopped job gives up its request), ADR-0036 (text jobs at work on the same thing), ADR-0047 (projects own their work), ADR-0053 (interface styles)

## Context

The guide, the tours and the hints explain every place, and a user can still be stuck: the explanation exists, but under a name the user does not have, and it does not know what their app looks like at that moment. A product cannot be created while no project is open; the user who thinks "I want an ad for my product" finds neither the reason nor the way round it.

A model can bridge the user's words and the guide's. Five choices shape that: what the model reads, what it learns about the user's app, what its answer may do, which model answers and who pays, and where the question is asked while the interface is being redrawn.

## Decision

1. **The answer is written from excerpts of the guide Bardo ships, chosen on the computer.** A ranking with no model picks up to a dozen sections for a question; the model also gets the guide's map (titles and headings) and may ask once, in its first reply only, for sections it was not given. The same ranking is the free result under the field and the whole feature when there is no key or no network. The guide is not sent whole, not embedded and not indexed on disk.
2. **Bardo adds facts about the app's state, never the user's work.** A situation built in `app` says where the user is, whether a project and a video are open, the stages' states, which keys and accounts exist and the kinds of jobs that failed. Keys, scripts, prompts, briefs, media, paths and text that came from a provider or a network never go; the user's own question goes as typed, with saved keys masked.
3. **The answer is structured, and Bardo checks it against what it sent.** Steps, pointers and sources come as JSON. A source must be a section sent for the question; a place must be one of the places sent, and an anchor one of that place's; a name in bold must occur in what was sent. What is not is dropped or marked. A place that needs an open project or video says so when it does not hold.
4. **An answer only points.** A pointer is a link, `bardo:show/<place>#<anchor>`, that opens a place and lights an anchor with a one-step card that does not hold the screen. Nothing is created, changed or paid from an answer, and no model output is run.
5. **Pointers reuse the tour registry.** No new way to find a control on screen: the anchors the tours light, plus anchors a screen tags for pointers alone, each with a stable code, in one place catalog that also says what each place needs.
6. **A question is a text job with its own, quick model, and a price bounded before it is sent.** The text port gains the model and a lowest effort per request; help defaults to the quick model and may use the main one. The limits (words of excerpts, one second look of bounded size, no second look in the second call) make the largest question computable, so the price shown is a bound, the budget is checked against it, and the bill never exceeds it. It is paid with the app's key and recorded under a *Help* cost purpose with no project. Each paid reply is kept on the job until saved.
7. **The prompt is built in**, as the claims check's instructions are. It is not a template kind: it holds the rules that keep the answer inside the guide, it changes with the guide in the same release, and it has nothing a user would tune, since the tone and the language come from the question.
8. **Enter never pays.** The paid row is never the default of the field; asking takes Ctrl+Enter or picking the row.
9. **It is asked where help lives.** In the Guide and its menu first; in the help button's menu and a panel over any screen once the interface styles bring that button; in the command palette when it lands. No title bar button and no navigation entry.

## Alternatives considered

- **The whole guide in a cached prompt.** About 100,000 tokens per language: many times the cost and the wait of a dozen sections on a first question, and a cache that lasts minutes while questions come hours apart. It also leaves nothing to show without a key.
- **Embeddings.** Better at synonyms than a lexical ranking, at the price of a second provider or a model on the computer and an index to keep in step with the guide. The map and the second look cover the same gap with what Bardo already has.
- **A model with tools that reads pages as it goes.** The number and size of its calls would not be bounded before sending. One second look of bounded size keeps the bound.
- **Letting the answer act** (open the project, fill the form). Against *AI-assisted, not automatic*, and it would turn a checked answer into something that must be trusted.
- **A user-editable template, or a template with fixed rules after it** as the ad script has. The fixed rules are the whole prompt here; a template would leave the user nothing but a way to break them.
- **A project's own Claude key when a project is open.** The question is about Bardo, not the project's work, and one question would then be paid and budgeted differently by where it was asked from.

## Consequences

- An answer is as good as the guide. A question the guide cannot answer shows as *not covered*, which is a gap to close in the guide, where every user gets it.
- The rule that every screen change updates its guide page and its tour now also feeds the answers and the pointers. A control with neither a tour step nor a pointer-only anchor cannot be pointed at.
- The text port, the adapter and the rates know a second Claude model, whose request differs from the main one's. Other jobs are untouched, and a later feature may ask for the quick model the same way.
- The place catalog becomes the one list of where a link can go and what a place needs; the command palette reads it too.
- A new use of data: the privacy policy's version rises when a user can first ask, and Bardo asks for it to be accepted again before using YouTube.
- A lexical ranking will miss some questions asked in words the guide never uses. The test questions, the map and the second look bound that; embeddings stay possible later behind the same function.
- The checks stop an answer from naming what Bardo did not send. They cannot stop a step whose words are wrong about a real place; the sources under every answer are there for that.
