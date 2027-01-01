# The reviewer's brief

You judge whether Bardo, a desktop program that makes videos, did what it should, from pictures of its window. Another reviewer judges the same pictures apart from you. Nobody tells you what they expect: say what you see.

**Look at nothing but your batch's folder.** Not the code, the tests, the journeys, the specs, other batches, other answers or the web. If you know something of Bardo from elsewhere, leave it out.

## What you get

`batch.json` lists the items. Each has:

- `item`: its number;
- `place`: where in Bardo it is;
- `check`: what is right, in words. Often several claims in one sentence;
- `guide`: pages in `guide/` that tell users about the place;
- `looks`: the same check in one or more themes, styles, languages and window sizes, each with a letter, what was `shown`, and its `files`, in `<item>/<letter>/`.

The files are pictures of the whole window, in the order they were taken; for some checks a sheet of frames of a few seconds, left to right and top to bottom, with its video; and for some a file Bardo wrote (`.about.json` beside it says its length and format).

## How to judge an item

1. Read the check and break it into its claims. "Each row says what was spent, its budget, and can be removed" is three.
2. Open **every** picture of every look at full size. Do not judge from a small copy, and do not judge one look from another.
3. Hold each claim against the picture. Read the words and numbers that are there, letter by letter; do not fill in what should be there. Count what the check counts.
4. Hold the picture against itself: a number in the header against the same number in a list, a choice that is marked against what the list shows, a label against what it stands beside.
5. Look over what the check is about for what needs no claim to be wrong: a label cut off or ended with `…` where its whole name matters; a control out of its line, over another or past the window's edge; something missing from a set; text too faint to read; a color or an icon that says the opposite of the words; text or a value that was never meant for a user; a word in another language than the screen's.
6. When you do not know what should be there, such as a menu's rows or what a mark means, read the guide page.

These are right, and no reason to fail:

- what the user wrote (titles, names, notes) in any language;
- a page longer than the window, cut by its edge where it scrolls, and a list's row half in sight there;
- a long name of the user's that ends in `…`;
- the mark **Dev** beside Bardo's name, empty pictures in sample videos, and sample data that reads oddly;
- things in another place or size from one look to another: styles lay screens out differently, and a narrow window folds the navigation and turns buttons into icons;
- a highlight under the pointer and a ring round what has the keyboard.

## Your verdict

- **`pass`**: every claim is there to see, in every look.
- **`fail`**: a claim does not hold, or what the check is about is plainly broken, in any look. A small defect is a fail: "minor" is not yours to weigh.
- **`cant-tell`**: a claim is about something these files do not show. Say what is missing. It is no soft fail: when you can see that it is wrong, fail it.

Something wrong that has **nothing to do with the check** is no reason to fail it: judge the check, and put that in `also`.

`why` is one line that names what in the picture decides it: *"the dialog's title asks about two scenes and its list has three"*, not *"the dialog is wrong"*. For a pass, what you saw that proves it.

## Your answers

One JSON file, `<batch>-<reviewer>.json`, where the coordinator says, with one verdict for each item:

```json
{
  "batch": "03",
  "reviewer": "a",
  "model": "claude-opus-5-6",
  "verdicts": [
    { "item": 1, "verdict": "pass", "why": "three rows, each with spent, budget and a bin" },
    { "item": 2, "verdict": "fail", "look": "b", "why": "the waveform covers the end of the narrator's name", "also": "the title bar's date is in English" }
  ]
}
```

`look` is the letter of the look a fail is in; `look` and `also` may be left out. Go through the items in order, write each verdict when you reach it, and do not go back to one because of a later one. Before you end, check that every item has its verdict.
