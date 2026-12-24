# ADR-0071: A review by AI is an opinion, in a job of its own

- Status: Accepted
- Date: 2026-12-24
- Issues: #789 (all seven reviews), #790 (what they share, and the script's), #794 (the dossier's)
- Builds on: ADR-0030 (a paid request is sent once), ADR-0058 (run ahead), ADR-0061 point 13 (the checker)
- Spec: `docs/spec/ai-reviews.md`

## Context

Bardo checks a script against facts: a dossier's entries, or an ad's claims. Nothing read what was made for how well it works, except the user. A second model, from another provider if the user wants, can read it for cents. Seven kinds of work can be read that way, and they had to share one design instead of seven.

## Decision

1. **A review only says.** It changes, locks and starts nothing, and its findings hold no step, no render and no run ahead. A model's taste is not a rule, and a gate on it would make the user argue with it. One shortcut heeds it (#794): *Confirm all waiting* passes over a dossier entry with a serious open finding, since confirming many at once is what lets a wrong one through. The entry is confirmed on its own row as any other.
2. **It is a job of its own, never the tail of the job that did the work.** The dossier check lives inside the job that writes the script, and a check that fails there fails a job whose script is fine. A review is worth less than what it reads, so it must not be able to spoil it.
3. **What follows by itself is noted when the work starts and started when it ends.** The estimate the user accepts holds both. The note, not the work's job, carries it across a restart. When it starts, the limits are looked at again, and one that does not fit is held with its reason on the stage: nobody is there to answer a question.
4. **One table for every kind.** A review names its kind, its thing within the kind, and the subject it read. A text is kept whole and a file by its fingerprint. The later reviews need no migration.
5. **It belongs to what it read.** A change puts it out of date and pays for nothing.
6. **On request always, by itself only where switched on**, by channel and by video, each review with its own switch, all off.
7. **It does not judge facts**, and says so where nothing else does. The dossier's compares entries with the notes of their research, and says that it reads the notes and not the pages. A list with no findings would otherwise read as a clean bill.
8. **On screen it is one of the AI checks.** English has one name for what the checker does, and two would ask the user to tell apart what Bardo does not.

Set aside: a score for each script (a number invites chasing it and says nothing to mend); a review that rewrites (the writer does, on request, under the rules of the writing, and the user accepts); a review that loops until it finds nothing (it pays without end, and a reviewer always finds something); a table for each kind.

## Consequences

- A review and the work it follows are two jobs in the list, and the second starts a moment after the first ends, while Bardo is open.
- In a run ahead a review may still be at work when the run ends, and is not in what the run says it spent, though it is in what the video spent.
- A checker without a key does not stop a script whose review is on, unlike the dossier check, which does.
- The findings are kept with the text they are about, so an old review can still be read after the script changed.
