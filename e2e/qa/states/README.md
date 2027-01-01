# States

A state is where a journey starts when getting there by hand would take many steps, or a provider: a plan of ninety scenes, a custom scene that stopped half-way, a clip whose file is gone. One state is one file of SQL here, put on the showcase with Bardo closed:

```toml
prepare = [["save-keys"], ["put", "plan-ninety"]]   # before the file's first journey
harness = ["put", "clip-gone"]                       # as a step, with Bardo closed
```

`bardo-e2e put <state>...` runs each in a transaction of its own. Besides SQLite's functions, its SQL has:

| Function | |
| --- | --- |
| `new_id()` | A new id. |
| `text_of(file)`, `bytes_of(file)` | What a file of the repository holds. |
| `keep(video, file, name)` | Copies a file of the repository (or, for a bare name, of the video's own folder) into the folder of that video, and gives `name` back. |
| `lose(video, name)` | Removes a file of the video's folder. |
| `keep_in(folder, file, name)` | As `keep`, for a folder of its own, such as a project's World. |
| `rename_in(folder, name, new)` | Gives a file of such a folder another name, and back. |

Rules: choose rows by what the showcase calls them (a title, a position), never by an id. Insert with `SELECT … FROM` the row it belongs to, so a state changes nothing where that row is missing: `cargo test -p bardo-e2e every_state` runs every file on an empty database, which is how a migration that breaks one is found. What a journey is there to prove is never put: it is done on screen.
