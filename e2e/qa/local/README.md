# Trying journeys on Linux

`play.sh` plays journeys on a Linux machine, in the same plan as the Windows runner and by the same rules: a target is one element, a result must not hold before its step, `until` holds all at once, every request has its recording. It answers in seconds where a pull request takes half an hour, so a journey is written here and proved there.

**It is no evidence.** Only the Windows runner's pictures and verdicts go to the reviewers.

## Once

1. What Bardo needs to build and run on Linux, plus the screen and the keyboard (Debian, Ubuntu):
   `apt install libasound2-dev pkg-config libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig-dev mesa-vulkan-drivers xvfb openbox xdotool imagemagick dbus-x11 at-spi2-core gir1.2-atspi-2.0 python3-gi`
2. The programs, into one folder:

   ```sh
   export CARGO_PROFILE_DEV_DEBUG=0
   cargo build -p bardo-ui --features showcase,qa-replay
   cargo build -p bardo-e2e --features bardo-app/qa-replay
   cargo build -p bardo-ai --bin claude-standin
   mkdir -p /tmp/bardo-qa/program && cp target/debug/bardo target/debug/bardo-e2e target/debug/claude-standin /tmp/bardo-qa/program/
   ```

   Again after a change to `crates/`; a change to a journey or a recording needs neither.
3. ffmpeg, where `cargo xtask fetch-ffmpeg` puts it or with `--ffmpeg <folder>`.
4. For the journeys that cut a product out of its photo, the model Bardo downloads, which is in no commit: the `file` of `crates/vision/cutout.toml`, from its `mirror`, into `.models/`. For those of the editor (voices told apart, the depth of a still), also `cargo xtask fetch-models`.

With no graphics card, `export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`.

## Playing

```sh
e2e/qa/local/play.sh e2e/qa/journeys/search.toml             # the first look its plan has
e2e/qa/local/play.sh --look all e2e/qa/journeys/search.toml  # every one of them: before pushing
e2e/qa/local/play.sh --only search-by-keyboard --tree e2e/qa/journeys/search.toml
```

- It says which step a journey stopped at and why, and which `expect` broke. Pictures, one per piece of evidence, its files under 1 MB and the stopped ones are in `/tmp/bardo-qa/shots/<file>-<look>/`. Look at them: a step that holds can still photograph the wrong thing.
- `--tree` also writes what was in the tree at each journey's end (`<journey>-end.txt`). That is how to learn what a place calls its controls: a journey that only goes there, with `only_the_picture`.
- `--steps` does the same after every step, with a picture.
- `--keep-seeds` starts from the seeds already made, though the program was built since: right while the change is to the window, wrong when it is to what a seed writes.
- Files in parallel: one screen each, `BARDO_QA_SCREEN=91 e2e/qa/local/play.sh …`. Four Bardos drawn by the processor are as many as four cores take. A file with `timezone` in it (`grep -l timezone e2e/qa/journeys/*.toml`) plays alone: the zone is the whole computer's, and a Bardo that starts meanwhile takes it.

## What it cannot tell

| | Here |
| --- | --- |
| What a field holds (`field`) | not read; the run lists those conditions as *not checked here* |
| `choose_file` | answered without a window: what the window shows or filters is not seen |
| `places`, Windows' display scale | a step with one stops the journey |
| `choose_file` | answered in place of the desktop's file window, which is not shown: what the window lists or starts with is for Windows |
| The title bar, drags of the window, the taskbar, Explorer, notifications | Windows' own: write them from the README of the journeys and prove them there |
| Keys | in a file of the run (`BARDO_QA_SECRETS`, in this build only), not in Credential Manager |
| A pointer at rest | the player moves it one pixel to make Bardo draw, so a row that comes to be under it lights up: before a search opens over the page, point at *Help* |
| Fonts, sharpness | other drawing than Windows': never judged here |
