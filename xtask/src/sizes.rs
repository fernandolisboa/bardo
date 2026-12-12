//! `cargo xtask lint-sizes`: the size ratchet of the interface styles
//! (issue #396, ADR-0053, `docs/spec/interface-styles.md`, "How it enters
//! the code"). Two counts of sizes the interface crate writes by hand.
//! The first is zero and has no allowance (issue #403): the check fails on
//! any size it counts. The second may only go down; `xtask/sizes.toml`
//! holds where it stands.
//!
//! The **first** count is what a second interface style or a density would
//! not reach. Outside the kit (`kit.rs`, `kit/`) and the arrangements (`layout.rs`,
//! `layout/`):
//!
//! - a text size (`text_sm()`, `text_size(..)`): text takes a role of the
//!   type scale through the kit (`text_body()`);
//! - a weight other than the scale's two, regular and semibold;
//! - a padding, gap or margin off the spacing scale (`gap_1p5()`,
//!   `p_px()`) or written as a literal (`px(px(6.))`, `gap(rems(0.3))`). A
//!   rem helper on a step of the scale (`gap_2()`, `px_3()`) is the scale
//!   and is not counted;
//! - a stock control built on the spot (`Button::new(..)`; a button
//!   group, input, select, checkbox, text area, progress bar, a popup
//!   menu's row or a tooltip, since issue #397): the kit builds them at the
//!   style's sizes.
//!
//! The **second** count is what the interface size would not reach: every
//! other size in literal px (`px(216.)`) outside tests, the kit's and the
//! arrangements' included. A size that follows the interface size goes
//! through `kit::scaled`; one that stays in px by rule (a hairline, the
//! focus ring, a picture) through `kit::fixed`. Neither is counted, and
//! neither is a `px(0.)`.
//!
//! The editor's modules are exempt from both: it is the same in every
//! style and keeps its size. Tests are left out: a file's tests are its
//! test module, which every file of the crate keeps last.
//!
//! The counts are of what the source says, by pattern. They cannot tell a
//! panel's padding, which follows density, from a fixed gap: the kit's
//! `panel` and `list_row` carry what a density moves, and a review checks
//! that a redrawn screen uses them.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::process::ExitCode;
use std::sync::OnceLock;

use anyhow::{Context as _, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};

/// The interface crate's sources, from the workspace root.
const ROOT: &str = "crates/ui/src";
/// Where the counts stand, from the workspace root.
const RECORD: &str = "xtask/sizes.toml";

/// The steps of the spacing scale as GPUI's rem helpers name them (0.25
/// to 2 rem), and the suffixes that are no size.
const ON_SCALE: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "8", "auto", "full"];
/// The type scale's two weights.
const WEIGHTS: [&str; 2] = ["NORMAL", "SEMIBOLD"];

const SPACING: &str = "(?:p|px|py|pt|pb|pl|pr|m|mx|my|mt|mb|ml|mr|gap|gap_x|gap_y)";

struct Patterns {
    text: Regex,
    weight_helper: Regex,
    weight_named: Regex,
    spacing_helper: Regex,
    spacing_literal: Regex,
    control: Regex,
    px: Regex,
    px_zero: Regex,
    tests: Regex,
    comment: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let regex = |pattern: &str| Regex::new(pattern).expect("a valid pattern (tested)");
        Patterns {
            text: regex(r"\.text_(?:xs|sm|base|lg|xl|2xl|3xl)\(\)|\.text_size\("),
            weight_helper: regex(
                r"\.font_(?:thin|extralight|light|medium|bold|extrabold|black)\(\)",
            ),
            weight_named: regex(r"\bFontWeight::(\w+)"),
            spacing_helper: regex(&format!(r"\.{SPACING}_([0-9a-z]+)\(\)")),
            spacing_literal: regex(&format!(r"\.{SPACING}\(\s*(px|rems)\(")),
            control: regex(
                r"\b(?:Button|ButtonGroup|Input|Select|Checkbox|Textarea|Progress|PopupMenuItem|Tooltip)::new\(",
            ),
            // Not the padding method `.px(..)`.
            px: regex(r"(?:^|[^.\w])px\("),
            px_zero: regex(r"(?:^|[^.\w])px\(0?\.?0*\)"),
            tests: regex(r"#\[cfg\(test\)\]\s*(?:pub(?:\([a-z]+\))? )?mod "),
            comment: regex(r"(?m)//.*$"),
        }
    })
}

/// What one file adds to each count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub text: usize,
    pub weights: usize,
    pub spacing: usize,
    pub controls: usize,
    /// Other sizes in literal px.
    pub px: usize,
}

impl Counts {
    /// What the file adds to the first count.
    pub fn first(self) -> usize {
        self.text + self.weights + self.spacing + self.controls
    }

    /// What the file adds to the second count.
    pub fn second(self) -> usize {
        self.px
    }
}

/// Which rules a file of the interface crate falls under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The editor's modules: counted in neither.
    Editor,
    /// The kit and the arrangements: where sizes are written. Counted in
    /// the second only.
    Kit,
    /// Everything else: counted in both.
    Screen,
}

impl Kind {
    /// `path` is relative to the interface crate's `src`, with `/`.
    pub fn of(path: &str) -> Kind {
        if path == "editor.rs" || path.starts_with("editor/") {
            Kind::Editor
        } else if path == "kit.rs"
            || path.starts_with("kit/")
            || path == "layout.rs"
            || path.starts_with("layout/")
        {
            Kind::Kit
        } else {
            Kind::Screen
        }
    }
}

/// Counts the sizes `source` writes by hand.
pub fn count(kind: Kind, source: &str) -> Counts {
    if kind == Kind::Editor {
        return Counts::default();
    }
    let p = patterns();
    // A file's tests are its test module, which it keeps last.
    let shipped = match p.tests.find(source) {
        Some(tests) => &source[..tests.start()],
        None => source,
    };
    let shipped = p.comment.replace_all(shipped, "");
    let literal_spacing = p
        .spacing_literal
        .captures_iter(&shipped)
        .filter(|found| &found[1] == "px")
        .count();
    let px = p.px.find_iter(&shipped).count() - p.px_zero.find_iter(&shipped).count();
    if kind == Kind::Kit {
        return Counts {
            px,
            ..Counts::default()
        };
    }
    Counts {
        text: p.text.find_iter(&shipped).count(),
        weights: p.weight_helper.find_iter(&shipped).count()
            + p.weight_named
                .captures_iter(&shipped)
                .filter(|found| !WEIGHTS.contains(&&found[1]))
                .count(),
        spacing: p
            .spacing_helper
            .captures_iter(&shipped)
            .filter(|found| !ON_SCALE.contains(&&found[1]))
            .count()
            + p.spacing_literal.find_iter(&shipped).count(),
        controls: p.control.find_iter(&shipped).count(),
        // A literal padding is in the first count already.
        px: px.saturating_sub(literal_spacing),
    }
}

/// The two counts: the ones found, or the ones allowed (a first of zero
/// and the second the record holds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub first: usize,
    pub second: usize,
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "first = {}, second = {}", self.first, self.second)
    }
}

/// How the counts found compare with what is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// As recorded.
    Holds,
    /// At least one went down and none up: the record has to follow, so
    /// the gain is kept.
    Gained,
    /// At least one went up: the first is over zero, or the second over
    /// its record.
    Slipped,
}

pub fn verdict(recorded: Record, found: Record) -> Verdict {
    if found.first > recorded.first || found.second > recorded.second {
        Verdict::Slipped
    } else if found == recorded {
        Verdict::Holds
    } else {
        Verdict::Gained
    }
}

/// Every file's counts, by its path under the interface crate's `src`.
fn survey(workspace: &Path) -> anyhow::Result<BTreeMap<String, Counts>> {
    let root = workspace.join(ROOT);
    let mut files = BTreeMap::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in
            std::fs::read_dir(&folder).with_context(|| format!("reading {}", folder.display()))?
        {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let name = path
                    .strip_prefix(&root)?
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                let source = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                files.insert(name.clone(), count(Kind::of(&name), &source));
            }
        }
    }
    Ok(files)
}

fn total(files: &BTreeMap<String, Counts>) -> Record {
    Record {
        first: files.values().map(|counts| counts.first()).sum(),
        second: files.values().map(|counts| counts.second()).sum(),
    }
}

/// What `xtask/sizes.toml` holds: the second count only. A `first` key is
/// refused, so the first count's allowance cannot come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    second: usize,
}

/// What the record's text allows: no size of the first count, and the
/// second it holds.
fn allowed(text: &str) -> Result<Record, toml::de::Error> {
    let stored: Stored = toml::from_str(text)?;
    Ok(Record {
        first: 0,
        second: stored.second,
    })
}

fn recorded(workspace: &Path) -> anyhow::Result<Record> {
    let path = workspace.join(RECORD);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    allowed(&text).with_context(|| format!("parsing {}", path.display()))
}

fn write(workspace: &Path, record: Record) -> anyhow::Result<()> {
    let text = format!(
        "# The size ratchet (`cargo xtask lint-sizes`; xtask/src/sizes.rs says what\n\
         # each count holds). The first count (text sizes, weights off the scale,\n\
         # paddings and gaps off the scale, stock controls built outside the kit) is\n\
         # zero and has no allowance: it is not recorded here, and the check fails on\n\
         # any size it counts.\n\
         \n\
         # Other sizes in literal px the interface crate still writes by hand. The\n\
         # number may only go down: lower it with `cargo xtask lint-sizes --record`\n\
         # in the change that removes a size, and never raise it. Zero before the\n\
         # interface size is offered.\n\
         second = {}\n",
        record.second
    );
    let path = workspace.join(RECORD);
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

fn list(files: &BTreeMap<String, Counts>) {
    println!(
        "{:<34} {:>5} {:>7} {:>7} {:>8} | {:>5}",
        "file", "text", "weight", "spacing", "controls", "px"
    );
    for (name, counts) in files {
        if counts.first() + counts.second() > 0 {
            println!(
                "{:<34} {:>5} {:>7} {:>7} {:>8} | {:>5}",
                name, counts.text, counts.weights, counts.spacing, counts.controls, counts.px
            );
        }
    }
}

/// Runs the check. `--list` prints every file's counts; `--record` writes
/// the counts found, which may only be lower than the ones recorded.
pub fn lint(workspace: &Path, args: &[String]) -> anyhow::Result<ExitCode> {
    let (mut listing, mut recording) = (false, false);
    for arg in args {
        match arg.as_str() {
            "--list" => listing = true,
            "--record" => recording = true,
            other => bail!("lint-sizes: unknown argument {other}"),
        }
    }
    let files = survey(workspace)?;
    let found = total(&files);
    if listing {
        list(&files);
    }
    let recorded = recorded(workspace)?;
    match verdict(recorded, found) {
        Verdict::Holds => {
            println!("lint-sizes: {found}, as recorded");
            Ok(ExitCode::SUCCESS)
        }
        Verdict::Gained if recording => {
            write(workspace, found)?;
            println!("lint-sizes: recorded {found} (was {recorded})");
            Ok(ExitCode::SUCCESS)
        }
        Verdict::Gained => {
            eprintln!(
                "lint-sizes: {found}, under the record ({recorded}). Keep the gain: run \
                 `cargo xtask lint-sizes --record` and commit {RECORD}."
            );
            Ok(ExitCode::FAILURE)
        }
        Verdict::Slipped => {
            eprintln!(
                "lint-sizes: {found}, over what is allowed ({recorded}). This change writes a \
                 size by hand. The first count has no allowance.\n\
                 \x20 first: text takes a role (`text_body()`, crates/ui/src/kit.rs), in regular \
                 or semibold; paddings and gaps use the scale's rem helpers (`_1` to `_6`, \
                 `_8`); stock buttons, inputs and selects are built by the kit.\n\
                 \x20 second: a size in px goes through `kit::scaled` (follows the interface \
                 size) or `kit::fixed` (a hairline, the focus ring, a picture).\n\
                 \x20 `cargo xtask lint-sizes --list` shows the counts by file."
            );
            Ok(ExitCode::FAILURE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(source: &str) -> Counts {
        count(Kind::Screen, source)
    }

    #[test]
    fn files_fall_under_the_right_rules() {
        assert_eq!(Kind::of("editor.rs"), Kind::Editor);
        assert_eq!(Kind::of("editor/timeline.rs"), Kind::Editor);
        assert_eq!(Kind::of("kit.rs"), Kind::Kit);
        assert_eq!(Kind::of("kit/families.rs"), Kind::Kit);
        assert_eq!(Kind::of("layout.rs"), Kind::Kit);
        assert_eq!(Kind::of("layout/bancada.rs"), Kind::Kit);
        assert_eq!(Kind::of("projects/scenes.rs"), Kind::Screen);
        assert_eq!(Kind::of("editor_notes.rs"), Kind::Screen);
        assert_eq!(Kind::of("kit_extras.rs"), Kind::Screen);
    }

    #[test]
    fn a_text_size_counts_and_a_role_does_not() {
        let counts = screen(
            "div().text_sm().child(a).text_xs().text_2xl().text_size(rems(0.8))\n\
             div().text_body().text_caption().text_color(ink).text_ellipsis()",
        );
        assert_eq!(counts.text, 4);
        assert_eq!(counts.first(), 4);
    }

    #[test]
    fn only_regular_and_semibold_are_weights_of_the_scale() {
        let counts = screen(
            "a.font_medium().font_bold().font_weight(FontWeight::MEDIUM)\n\
             b.font_semibold().font_normal().font_weight(gpui_kit::FontWeight::SEMIBOLD)",
        );
        assert_eq!(counts.weights, 3);
    }

    #[test]
    fn spacing_on_the_scale_is_the_scale() {
        let on = screen(
            "div().p_1().px_2().py_3().gap_4().mt_5().mb_6().gap_x_8().p_0().mx_auto().gap_y_2()",
        );
        assert_eq!(on.first(), 0);
        let off = screen(
            "div().gap_1p5().px_0p5().p_px().mt_10().gap_x_2p5()\n\
             div().pl(px(6.)).gap(rems(0.3)).p( px(3.))\n\
             div().p(t.panel).gap(kit::scaled(6.)).px(pad)",
        );
        assert_eq!(off.spacing, 8);
        // The literal paddings in px are not counted twice.
        assert_eq!(off.px, 0);
    }

    #[test]
    fn a_stock_control_built_on_the_spot_counts() {
        let counts = screen(
            "Button::new(\"save\").small()\nInput::new(&state)\nSelect::new(&state)\n\
             InputState::new(window, cx); SelectState::new(a, b, window, cx);\n\
             DropdownButton::new(\"more\"); kit::button(\"save\", label, Rank::Primary)",
        );
        assert_eq!(counts.controls, 3);
    }

    #[test]
    fn a_literal_px_counts_in_the_second_unless_zero_or_through_the_kit() {
        let counts = screen(
            "div().w(px(216.)).h(px(4.)).top(px(0.)).left(px(0.0)).size(px(0))\n\
             const HEIGHT: Pixels = px(32.);\n\
             div().w(kit::scaled(216.)).border(kit::fixed(2.)).px(pad).w(gpui_kit::px(9.))",
        );
        assert_eq!(counts.px, 4);
        assert_eq!(counts.first(), 0);
    }

    #[test]
    fn the_kit_and_the_arrangements_are_in_the_second_count_only() {
        let source = "Button::new(id).xsmall(); div().text_sm().gap_1p5().pl(px(6.)).w(px(40.))";
        let kit = count(Kind::Kit, source);
        assert_eq!(kit.first(), 0);
        // Its literal padding is a literal px like any other.
        assert_eq!(kit.px, 2);
        let screen = count(Kind::Screen, source);
        assert_eq!((screen.first(), screen.px), (4, 1));
    }

    #[test]
    fn the_editor_tests_and_comments_are_left_out() {
        let source = "div().text_sm().w(px(40.))";
        assert_eq!(count(Kind::Editor, source), Counts::default());
        let with_tests = "/// Not `text_sm()` or px(3.).\n\
                          fn row() { div().text_xs() } // .w(px(8.))\n\
                          #[cfg(test)]\nmod tests { fn a() { div().text_sm().w(px(40.)); } }";
        let counts = screen(with_tests);
        assert_eq!((counts.text, counts.px), (1, 0));
    }

    #[test]
    fn the_counts_may_only_go_down() {
        let recorded = Record {
            first: 10,
            second: 5,
        };
        let found = |first, second| verdict(recorded, Record { first, second });
        assert_eq!(found(10, 5), Verdict::Holds);
        assert_eq!(found(9, 5), Verdict::Gained);
        assert_eq!(found(10, 0), Verdict::Gained);
        assert_eq!(found(11, 5), Verdict::Slipped);
        // A gain in one never pays for a slip in the other.
        assert_eq!(found(0, 6), Verdict::Slipped);
    }

    #[test]
    fn the_first_count_has_no_allowance() {
        let allowed = allowed("second = 5\n").unwrap();
        assert_eq!(
            allowed,
            Record {
                first: 0,
                second: 5
            }
        );
        let found = |first, second| verdict(allowed, Record { first, second });
        assert_eq!(found(0, 5), Verdict::Holds);
        assert_eq!(found(1, 5), Verdict::Slipped);
        // A lower second never pays for a size of the first.
        assert_eq!(found(1, 0), Verdict::Slipped);
        // The record cannot grant one either.
        assert!(super::allowed("first = 3\nsecond = 5\n").is_err());
    }

    #[test]
    fn the_record_matches_the_interface_crate() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let found = total(&survey(workspace).unwrap());
        assert_eq!(
            verdict(recorded(workspace).unwrap(), found),
            Verdict::Holds,
            "the interface crate holds {found}; see `cargo xtask lint-sizes`"
        );
    }

    #[test]
    fn the_kit_and_the_arrangements_write_no_spacing_or_weight_off_the_scale() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let root = workspace.join(ROOT);
        // The check counts the kit and the arrangements in the second
        // only, since text roles and stock controls are built there. Their
        // weights and their paddings and gaps are held to the scale here,
        // counted as a screen's would be.
        let mut seen = 0;
        for name in survey(workspace).unwrap().into_keys() {
            if Kind::of(&name) != Kind::Kit {
                continue;
            }
            let source = std::fs::read_to_string(root.join(&name)).unwrap();
            let counts = count(Kind::Screen, &source);
            assert_eq!((counts.weights, counts.spacing), (0, 0), "{name}");
            seen += 1;
        }
        assert!(seen >= 10, "the kit and the arrangements were found");
    }

    #[test]
    fn no_screen_writes_a_size_of_the_first_count() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let slipped: Vec<String> = survey(workspace)
            .unwrap()
            .into_iter()
            .filter(|(_, counts)| counts.first() > 0)
            .map(|(name, counts)| format!("{name}: {}", counts.first()))
            .collect();
        assert!(slipped.is_empty(), "{slipped:?}");
    }

    #[test]
    fn the_shell_writes_no_size_in_literal_px() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let root = workspace.join(ROOT);
        // The second count, for what Bancada's shell draws (#398): the
        // title bar, the navigation and the columns around a screen, and
        // for the bars over a screen (#399); and for the Overview and
        // the lists of videos with their miniatures (#400).
        for name in [
            "layout.rs",
            "layout/bancada.rs",
            "layout/bancada/videos.rs",
            "kit/miniature.rs",
            "overview.rs",
            "projects/list.rs",
            "shell.rs",
            "title_bar.rs",
            "project_switcher.rs",
        ] {
            let source = std::fs::read_to_string(root.join(name)).unwrap();
            assert_eq!(count(Kind::Screen, &source).px, 0, "{name}");
        }
    }
}
