# The calibration set

Reviewers judge the AI QA from pictures, so first we see whether they can: 34 checks whose answers we know, each given once by a Bardo that is right and once by one with a defect put in. They may judge a pass when they catch at least 90% of the defects and fail at most 5% of the right ones. How to run it: `docs/qa/coordinator.md`. The results so far: `docs/qa/calibration.md`.

**A reviewer never reads this folder.**

- `plants.toml`: the checks (`K.01`…), each with its one defect, in words and as the QA build draws it.
- The other files: the journeys that take their pictures, in the format of `../journeys/`. Each is played in one look (`look = "light"`, `"dark"`, `"terminal"`, `"contrast"`, `"pt-BR"` or `"narrow"`), twice: right, then planted.

`.github/workflows/qa.yml` plays them on a push to `qa/calibration…` and on a pull request that changes them.

## How a defect gets in

The QA build has the feature `qa-plant`. It changes nothing until `BARDO_QA_PLANT` names a file of defects, which the runner writes for each journey of the planted run, so right and planted pictures come from the same program. `cargo xtask package` refuses to ship a program that has it.

| `plant` | What is drawn |
| --- | --- |
| `{ text = { key, is } }` | the interface's text of that key, in every language |
| `{ value = { shows, is } }` | a text with something filled in, or an amount, by what it comes out as |
| `{ button = { named, how } }` | a button `gone`, in another rank (`primary`, `quiet`, `danger`), `{ cut = px }` or `{ moved = [x, y] }` |
| `{ chip = { says, tone } }` | a chip in another state's color and icon |
| `{ menu-row = { named } }` | a menu without that row |
| `{ color = { token, is } }` | another color: `text`, `text2`, `accent`, `border`, `border-strong` |
| `{ chosen = { named } }` | another choice marked as the one in force |
| `{ ring = { by } }`, `{ progress = { percent } }`, `{ panel = { up } }` | a tour's ring off its place, bars that stand there, the jobs panel too high |

`in_file = { holds, is }` changes the copy of a file that the reviewers get.

Another of these needs no code. One that met nothing on screen fails its run, and `review deal` deals no calibration with a failed run, so a defect that was not drawn is never counted as missed. A `text` only has to be looked up to count as drawn: see it in the picture.

## Adding one

- Write the check as the catalog writes them: what is right, in several claims, with no hint of which one breaks. What is wrong must be there to see in the picture, or against the check's words or the guide page.
- One journey for a check, whose `until` holds with the defect and without it: wait for something else than what is gone.
- Not for what no reviewer could know, such as a price that is off by a cent and agrees with nothing else on screen.
- Play it before you trust it: the set says something about reviewers only when each defect is plain to someone who knows where to look.
