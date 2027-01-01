# The coordinator's brief

One session runs a pass of the AI QA, from the workflow to the closed checks. What the pass is and why: `docs/spec/ai-qa.md`. **Do not start one** until the owner has said so; a calibration run costs nothing and may be made at any time.

You know what the harness thinks, so you never judge a check yourself, and you never tell a reviewer anything but what is under *Reviewers* below.

## 1. Calibrate

Reviewers may close checks only when reviewers of the same model, with the same brief, passed on the calibration set (`e2e/qa/calibration/README.md`): at least 90% of the planted defects caught, and of the right ones at most 5% failed and at most 5% left at *can't tell*. `docs/qa/calibration.md` has the runs so far. Calibrate again when the model or `reviewer.md` changes in what it asks.

1. Push a branch `qa/calibration-<something>`, or take a pull request's run that played the set.
2. Get the evidence and deal it, as in 3.
3. Two reviewers for each of the two batches, each a fresh session. No one gets both batches: each check is right in one and planted in the other.
4. `cargo run -p bardo-e2e -- review score <out>` prints the score and the verdicts that were wrong. Read the `why` of every fail it counts as a catch: one that names something else caught nothing. Name those (`01-a-7`: batch, reviewer, item) after the folder and score again.
5. Below the bar, find out why before you run again. A check that reads as if it allowed the defect, a picture that does not show it, or a brief that did not say where to look are ours to fix. Do not write the planted defects into the brief. Then new sessions judge again. If Claude Opus 5.6 still misses it, Claude Fable 5.2 takes the same set.

## 2. Run the pass

Push `qa/pass-N`, or start **AI QA** by hand with the pass's number. The summary of the run says what the harness made of it. A journey that stopped has no evidence after that step: read `<journey>.stopped-NN.png` in `qa-harness-NN`, fix the journey, and run again. After the same journey stops twice for the same reason, leave it and say so.

Never change a check's text to make it pass. Never run the capture run again for a pass.

## 3. Deal

Download into one folder, each artifact in a folder of its name:

```
run/
  plan.json              both from qa-verdicts
  verdicts.json
  qa-evidence-01/…       every qa-evidence-NN
```

```
cargo run -p bardo-e2e -- review deal run out
```

`out/batches/NN` is all a reviewer gets. `out/key.json` says which check each number is: no reviewer sees it, and it stays out of every prompt. Keep `out` outside the repository's folder.

Batches are by place, at most 60 pictures each. What the run was to record and did not is printed, and its checks stay open in the tally. A calibration that is not whole, or that stopped or drew no defect somewhere, is not dealt at all.

## 4. Reviewers

For each batch two fresh sessions on Claude Opus 5.6, effort medium, that know nothing of the work so far. Each is told this and no more:

> Read `<repository>/docs/qa/reviewer.md` and do what it says. Your batch is `<out>/batches/NN`. You are reviewer `a`. Write your answers to `<out>/answers/NN-a.json`. Open nothing else.

They are `a` and `b`; the third, where there is one, is `c`. A session that was cut off is started anew, from the first item.

## 5. Tally

```
cargo run -p bardo-e2e -- review tally out
cargo run -p bardo-e2e -- review again out
```

| The reviewers said | Then |
| --- | --- |
| pass, pass | the check is closed |
| one fail | a third reviewer: `again` makes batches of these, without saying why; give them to new sessions and tally again |
| two fails | a bug |
| anything else | back to its journey: the evidence was not enough. Read the `why` and take a better picture |

`tally` names each check where the reviewers and the harness differ. Look at every one: either the journey asserts too little or the reviewers missed something. A harness failure that two reviewers passed stays open until you know which.

`also` in the answers is what a reviewer noticed beside the check. It closes nothing: look at each, and file what is real.

## 6. Bugs and the table

One issue for a cause, not for each check: what is wrong, the reviewers' reasons in their words, the checks, the looks, and the run's link. Then keep its pack for 90 days with `qa-keep.yml`.

`out/tally.md` is the pass's table. It goes to `docs/qa/pass-YYYY-MM.md` and the tracking issue, with the model, how many batches, the calibration it stands on, and how many checks each kind of verdict closed. Then close the issues it settled, with a link to the table.
