# ADR-0068: An excerpt for commentary is declared, tied to what is said of it, and measured, never judged

- Status: Accepted
- Date: 2026-12-22
- Issue: #478 (tracking #468)
- Spec: `docs/spec/dossier.md`, section *Excerpts for commentary*
- Amends: ADR-0056 (point 6: a sixth basis, *commentary or criticism*, for footage; point 9: a file with that basis is never offered to a scene; point 10: measures of excerpts beside the reuse share)
- Builds on: a file is the user's to bring (ADR-0052), localized versions (ADR-0023), project packages (ADR-0048), run ahead (ADR-0058), the reading kept by file (ADR-0065 point 11)

## Context

ADR-0056 lets someone else's material into a video in two ways: found in a bank under a licence Bardo knows, or brought by the user on a basis they declare. Neither fits a video that criticises a film, since the film has no such licence and nobody gave permission. The owner decided on 2026-12-09 that Bardo offers excerpts for commentary, as an option kept ready and not as the usual way to make a video.

Whether a use is fair is decided by courts, case by case. A program that said *fair* would be wrong at the user's expense, and one that said *unfair* would stop work that is allowed. YouTube says as much of itself. Yet what weighs in such a judgment is partly plain to see in a cut: how much is shown, whether anyone speaks about it, what it is there for.

Three things in Bardo as it is stand in the way. Footage placed on the cut is the whole file, and pushes the pictures after it out of step with the voice. A cut is left behind by a new scene plan or narration, with everything said on it. And a render outlives the cut it came from.

## Decision

1. **A sixth basis, *commentary or criticism*, for footage.** It is a declaration like the others: the work typed, a credit line, a tick, a time. Bardo assumes no fair use (ADR-0056 point 5 stands), judges nothing, downloads nothing and never asks where the file came from.
2. **An excerpt reaches the cut, not a file.** A file on this basis enters the timeline only as a stretch marked on its footage map. It is no found scene: the scene picker leaves it out and the planner is never told of it. Bardo proposes none and places none, in a run ahead either.
3. **An excerpt says what comments on it.** It names sentences of the narration and a purpose. Bardo lists the likely sentences and ticks none. A tie keeps the sentence's words, so it survives a new narration that still says them and is openly lost when it does not.
4. **An excerpt belongs to the video, and the cut plays it.** Its purpose, ties and stretches of the file are kept apart from the cut, and each clip on the cut names the excerpt it plays. The cut is the truth for what is shown: saving it gives the excerpt its stretches. An excerpt that lost its cut can be put back at its sentence.
5. **Placing one keeps the voice in step.** Over the voice it covers pictures; in a pause it opens the same gap on every track. While no voice plays under it, trimming, deleting or taking it off moves every track together; over the voice, its time goes to a picture beside it that is not another excerpt. Each is one undoable edit.
6. **Measured, never enforced.** Length, share of the file, commentary time and number of works are shown, with limits that are settings and Bardo's own rules of thumb. Warnings block nothing and ask for no tick, and no text calls a use fair, unfair, safe or risky.
7. **The record is of the render.** A render keeps which excerpts it shows, when, the sentences spoken and what the measures need, and the reviews of a rendered file read that. What the user declared is read when the record is written. A file changed to this basis or from it puts the renders that show it out of date. The record goes out as a text file beside the export's metadata, and to no network.
8. **Excerpts play their own sound**, in a slice of its own on top of what highlights bring to the picture track.

## Consequences

- Bardo can now publish footage with nothing but the user's word that it may. The record and the measures help the user to look at the use, and to answer for it; they do not protect the channel, and the guide says so.
- One basis behaves unlike the other five: its file cannot be dragged whole or shown by a scene. Footage declared this way after it was cut stays where it is and warns until something is said of it.
- Declaring this basis for footage already on the cut starts the editor's undo history anew.
- The cut's picture items gain the excerpt they play, and renders with excerpts keep more than their files. Cuts and renders without one read as before.
- Commentary time counts any narration near an excerpt, on the subject or not. The ties say what the comment is, on the user's word.
- The two ways of placing footage would serve any footage. They are built for excerpts here, and offering them for the rest is a small step for whoever needs it.
- Highlights ask for no basis (ADR-0065) and excerpts do. The difference is meant: a highlight is openly a part of one source, while an excerpt is mixed into the channel's own film, where only the declaration and the credit tell it apart.

## Alternatives considered

- **The basis *other*, as today**: dropped. It works, and says nothing of what is shown or why.
- **Blocking above a limit, or a tick to go on**: dropped. No number is right, and the choice is the user's.
- **A model that judges the use, or ties the sentences**: dropped. It would be the assumption ADR-0056 refuses, at a price.
- **Excerpts as found scenes**, which keep their place through a new narration: dropped. A scene is as long as its words, and an excerpt is as long as what it has to show. *Put back on the cut* gives most of what was wanted.
- **Start and end fixed by the map, with trims only inside them**: dropped. Two truths about one length, and a trip to the map for one more second.
- **The purpose and ties kept on the clip in the cut**: dropped. The first new narration would lose them.
- **The record worked out from today's cut**: dropped. It would describe a file it does not match.
- **Pictures on this basis**: left out until asked for; *other* takes them.
