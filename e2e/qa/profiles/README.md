# Data of an older Bardo

`0.9.0/backup.zip` is a backup, with its media, that Bardo 0.9.0 itself made
(Settings → Backup, here by its `bardo-e2e backup <zip> media`). It is the
showcase of that version with three videos cut, narrated and rendered for X:

| Video | What it is |
|---|---|
| The probe that never came back | narrated, with footage, music, a sound effect and a composed scene |
| The lamp that makes your desk a set | an ad, on a 9:16 cut |
| The keeper of the dish | performed: its take covers the whole cut |

A journey starts from it with

```toml
prepare = [["restore", "{repository}/e2e/qa/profiles/0.9.0/backup.zip", "now"], ["save-keys"], ["proxies"], ["wait-jobs"]]
```

`restore <zip> now` puts the backup in place as the next start of Bardo would,
and the command after it brings the database up to date. For a journey about
the update itself, leave `now` out: Bardo puts the backup in place when it
opens. See `journeys/highlight-edit-before.toml`.

The probe rendered for YouTube, 9:16, is beside it: `render-youtube.mp4`, a
file of that version too, kept out of the backup so that the other journeys
start with one file a video. `journeys/render-before.toml` puts it in the
video's folder and writes the row 0.9.0 wrote for it.

## Making it again

Only if the file is lost: what it holds must come from the old version, so it
is never written by hand. In a worktree of the tag `v0.9.0`:

1. `git apply` the patch beside it, which gives the ad and the performed video
   a cut in that version's `seed-showcase`.
2. Build `bardo-e2e`, and run `seed-showcase` with an empty data folder.
3. `render x` once for each video, with its title in `BARDO_VIDEO`.
4. `wait-jobs`, then `backup <zip> media`.
