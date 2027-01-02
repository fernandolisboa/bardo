# Data of older releases

What a user of an older release has on disk when this version opens for the first time. A journey about an update starts from one:

```toml
harness = ["seed-release", "v0.5.1"]
harness = ["seed-release", "v0.9.0", "UPDATE user_profile SET ui_theme = 'fixed:slate'"]
```

`bardo-e2e seed-release` starts Bardo's data over, puts the release's database and media where that release kept them and moves the projects' folders to this computer. It opens nothing, so the update happens in front of the picture. Each SQL after the version runs on the old database: what its user had set otherwise.

| File | Schema | Made by |
| --- | --- | --- |
| `v0.4.0.zip` | 78 | Bardo 0.4.0, before projects had folders |
| `v0.5.1.zip` | 88 | Bardo 0.5.1, with the layouts Workspace and Studio |
| `v0.6.0.zip` | 124 | Bardo 0.6.0 |
| `v0.7.0.zip` | 136 | Bardo 0.7.0 |
| `v0.8.0.zip` | 137 | Bardo 0.8.0 |
| `v0.9.0.zip` | 140 | Bardo 0.9.0 |
| `v0.5.1.bardo-settings` | | The settings file of Bardo 0.5.1 with the theme *Black gold* always on and the layout *Studio*. Its password is `tide pools at dawn` |
| `v0.6.0` to `v0.9.0`, `.bardo-settings` and `.bardo-project` | | The settings file of each, with the same password, and its project *Archives* as a package |
| `v0.9.0-render.mp4` | | *The probe that never came back* rendered for YouTube by Bardo 0.9.0, encoded again smaller. The journey that uses it (`channels-older-depth.toml`) writes its row in the old database |

Each was made on Linux from the release's own tag, with its own `bardo-e2e`: `seed-showcase`, then `backup <zip> media` (and `export-settings`). The videos and sounds inside were made shorter and smaller to fit the repository; nothing else was touched. They hold the showcase's invented channels and no key, account or person.

They are never made again: a change to one would no longer be what that release left. A release whose data an update has to carry gets a file of its own.

## `0.9.0/`: a video cut and rendered by that release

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

### Making it again

Only if the file is lost: what it holds must come from the old version, so it
is never written by hand. In a worktree of the tag `v0.9.0`:

1. `git apply` the patch beside it, which gives the ad and the performed video
   a cut in that version's `seed-showcase`.
2. Build `bardo-e2e`, and run `seed-showcase` with an empty data folder.
3. `render x` once for each video, with its title in `BARDO_VIDEO`.
4. `wait-jobs`, then `backup <zip> media`.
