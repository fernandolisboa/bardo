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

Each was made on Linux from the release's own tag, with its own `bardo-e2e`: `seed-showcase`, then `backup <zip> media` (and `export-settings`). The videos and sounds inside were made shorter and smaller to fit the repository; nothing else was touched. They hold the showcase's invented channels and no key, account or person.

They are never made again: a change to one would no longer be what that release left. A release whose data an update has to carry gets a file of its own.
