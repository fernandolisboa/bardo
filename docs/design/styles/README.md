# Interface styles: screens

Every place of Bardo in each interface style (`docs/spec/interface-styles.md`, ADR-0053; the screens in words are in [`../styles.md`](../styles.md)), as contact sheets. Each style has a sheet per language in the light and the dark theme a new profile has (Paper and Graphite), and a sheet of a few places across every theme. All at 1000 × 700, 100% interface size and comfortable density, each style's scenes in its own view, the accent on *Automatic*.

| Style | Paper, pt-BR | Paper, en-US | Graphite, pt-BR | Graphite, en-US | Every theme |
| --- | --- | --- | --- | --- | --- |
| Bancada | [sheet](bancada/screens-pt-paper.jpg) | [sheet](bancada/screens-en-paper.jpg) | [sheet](bancada/screens-pt-graphite.jpg) | [sheet](bancada/screens-en-graphite.jpg) | [sheet](bancada/every-theme.jpg) |
| Palco | [sheet](palco/screens-pt-paper.jpg) | [sheet](palco/screens-en-paper.jpg) | [sheet](palco/screens-pt-graphite.jpg) | [sheet](palco/screens-en-graphite.jpg) | [sheet](palco/every-theme.jpg) |
| Caderno | [sheet](caderno/screens-pt-paper.jpg) | [sheet](caderno/screens-en-paper.jpg) | [sheet](caderno/screens-pt-graphite.jpg) | [sheet](caderno/screens-en-graphite.jpg) | [sheet](caderno/every-theme.jpg) |

A sheet of places reads left to right, six to a row: Overview, Research, Themes, Videos, World, Styles; Narrators, Products, Templates, Channels, Accounts, Performance; Jobs, Costs, and a video's stages: Dossier, Brief, Script, Narration; Capture, Scenes, Clips, Edit (the editor), Render, Publish; the Settings tabs: Keys, Networks, Publishing, Appearance, Metrics, Dossier; Media banks, Storage, Project, Backup, About, then the Global library's tabs: World; Styles, Narrators, Products, Templates, the Guide, the Ask panel; the Appearance panel and the command palette, each over the Overview.

A sheet of every theme has a pair of rows per place, the light themes over the dark ones: the Scenes stage, Costs, and the Appearance panel. Left to right, Paper, Sand, High contrast light, Brass, Phosphor light over Graphite, Slate, High contrast dark, Black Gold, Phosphor.

## Making them again

The sheets are made from a walk of the showcase build, which shows just the screens they need (`Sheet::shots_of` in `crates/app/src/sheets.rs`), then laid out by `bardo-e2e`:

```sh
cargo build -p bardo-e2e && cargo build -p bardo-ui --release --features showcase
# With the sample data seeded (`bardo-e2e seed-showcase`, `bardo-e2e render youtube`),
# take each screenshot as the walk hands it over (see e2e/README.md):
target/release/bardo --showcase <folder> --sheets [--style <code>] [--only <text>]
target/debug/bardo-e2e sheets <folder> docs/design/styles
```

Taken on Linux, so the high contrast themes show the Linux system font; on Windows they use the system's UI font. The theme tokens live in `crates/app/data/themes.json`, the styles' values in `crates/app/data/styles.json`. The sheets of the interface before the styles are in [`../earlier/`](../earlier/README.md).
