//! A refusal that another place solves has the button that goes there
//! (issue #965): no screen draws one without it, and on a fresh install
//! every paid button leads to the key it lacks.

use std::collections::BTreeSet;
use std::path::Path;

use bardo_app::bardo_domain::{Provider, Stage, UiStyle};
use bardo_app::{Bardo, Destination, GuidePlace, SettingsTab, Text, WayOut};
use gpui_kit::prelude::*;
use gpui_kit::{
    ClickEvent, Context, Entity, Modifiers, TestAppContext, VisualTestContext, Window, size,
};

use crate::attention_tests::{shell_on, shell_over};
use crate::covered_tests::Screen;
use crate::kit::choice_tests::sources;
use crate::kit::{self, Tone, paid_drawn};
use crate::parts::OnClick;
use crate::{appearance, headless};

/// What the ways of drawing words take a text through. A text held in a
/// variable may be a refusal: only the kit's pieces for one draw it.
const DRAWN_BARE: [&str; 6] = [
    "kit::notice(",
    "kit::field_error(",
    "kit::field_note(",
    "muted(cx, ",
    ".failed(",
    "bar_said(",
];

/// `tr(bardo, <a variable>)` right inside one of [`DRAWN_BARE`], for the
/// names a refusal goes by.
fn bare(source: &str) -> Vec<String> {
    let held = |name: &str| {
        if name.contains("::") {
            return false;
        }
        let name = name.trim_start_matches('*');
        let name = name.rsplit('.').next().unwrap_or(name);
        [
            "error", "problem", "refusal", "why", "reason", "block", "held",
        ]
        .contains(&name)
    };
    let mut found = Vec::new();
    for piece in DRAWN_BARE {
        for (at, _) in source.match_indices(piece) {
            let call: String = source[at..].chars().take(160).collect();
            let call: String = call.split_whitespace().collect::<Vec<_>>().join(" ");
            let call = call.split(';').next().unwrap_or_default();
            let Some((_, rest)) = call.split_once("tr(bardo, ") else {
                continue;
            };
            let name = rest.split(')').next().unwrap_or_default();
            if held(name) {
                found.push(call.to_owned());
            }
        }
    }
    found
}

#[test]
fn no_screen_draws_a_refusal_without_its_way_out() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let mut stray = Vec::new();
    for path in files {
        let name = path.strip_prefix(&root).unwrap().to_string_lossy();
        let name = name.replace('\\', "/");
        if name.starts_with("kit/") || name.ends_with("_tests.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        stray.extend(
            bare(&source)
                .into_iter()
                .map(|call| format!("{name}: {call}")),
        );
        // Sentences the app puts together, and who tells their buttons.
        for (says, ways) in [
            ("run_halt_advice(", "step_ways_out("),
            ("run_halt_detail(", "run_ways_out("),
            ("run_posts_left_out(", "run_ways_out("),
            (".halt_text(", "halt_way_out("),
            (".upload_failure_text(", "Text::UploadFailureReconnect"),
            (".extra_lack_text(", "to_key("),
        ] {
            assert!(
                !source.contains(says) || source.contains(ways),
                "{name} says {says}) with no button: {ways}) tells it"
            );
        }
        // Who takes the bare words of a refusal draws its buttons itself.
        if source.contains("kit::words(") {
            assert!(
                ["ways_out(", "way_action(", "said_as(", "refused"]
                    .iter()
                    .any(|piece| source.contains(piece)),
                "{name} takes the words of a refusal and draws no way out"
            );
        }
        // A held button's tooltip repeats what the page says with a button.
        if source.contains("kit::tip_words(") {
            assert!(
                source.contains("kit::said("),
                "{name} says a refusal in a tooltip alone"
            );
        }
    }
    assert!(
        stray.is_empty(),
        "say it with `kit::said`, `field_refusal`, `note_said` or `refused`:\n{}",
        stray.join("\n")
    );
    assert_eq!(
        bare("kit::notice(Tone::Danger, tr(bardo, error), cx)").len(),
        1
    );
}

/// The paid buttons that go on with no key, and why. The rest end in a line
/// with a button.
const GOES_ON: &[(&str, &str)] = &[
    (
        "overview-",
        "opens the video, where its stage says what lacks",
    ),
    ("draw-look", "asks for the description first"),
    (
        "plan-scenes",
        "asks first, for it drops the pictures there are",
    ),
];

fn press(what: &'static str, said: &str, screen: &mut Screen) {
    let at = (screen.cx.debug_bounds(what)).unwrap_or_else(|| panic!("{said}: no {what}"));
    screen.cx.simulate_click(at.center(), Modifiers::none());
    screen.cx.run_until_parked();
}

/// The ways out drawn now, by code.
fn ways(screen: &mut Screen) -> BTreeSet<&'static str> {
    [
        "way-out-keys",
        "way-out-work",
        "way-out-about",
        "way-out-accounts",
        "way-out-narrators",
        "way-out-channels",
        "way-out-networks",
        "way-out-banks",
        "way-out-dossier",
    ]
    .into_iter()
    .filter(|way| screen.cx.debug_bounds(way).is_some())
    .collect()
}

#[gpui_kit::test]
fn a_paid_button_with_no_key_leads_to_its_row(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let screen = &mut screen;
    let mut pressed = 0;
    let mut stuck = Vec::new();
    for place in GuidePlace::all() {
        // The editor covers the window, and has a test of its own.
        if place == GuidePlace::Stage(Stage::Edit) {
            continue;
        }
        let open = |screen: &mut Screen| {
            // From another place, so that what was said before is gone.
            let overview = GuidePlace::Screen(Destination::Costs);
            screen.open(UiStyle::Bancada, overview, 1260., 3000.);
            paid_drawn::take();
            screen.open(UiStyle::Bancada, place, 1260., 3000.);
            paid_drawn::take()
        };
        let buttons = open(screen);
        for id in buttons.into_keys() {
            let said = format!("{place:?}, {id}");
            let Some(on_click) = open(screen).remove(&id).flatten() else {
                continue;
            };
            let on_click: OnClick = on_click;
            screen.cx.update(|window, cx| {
                on_click(&ClickEvent::default(), window, cx);
                window.refresh();
            });
            screen.cx.run_until_parked();
            pressed += 1;
            if ways(screen).is_empty() && !GOES_ON.iter().any(|(of, _)| id.starts_with(of)) {
                stuck.push(said);
            }
        }
    }
    assert!(stuck.is_empty(), "no way out after:\n{}", stuck.join("\n"));
    assert!(pressed > 10, "only {pressed} paid buttons were pressed");
}

#[gpui_kit::test]
fn the_refusal_leads_to_the_row_of_who_writes(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    bardo
        .create_channel(bardo_app::bardo_domain::ChannelDraft {
            name: "Abyss".into(),
            niche: "deep sea creatures".into(),
            ..Default::default()
        })
        .unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let screen = &mut screen;
    let themes = GuidePlace::Screen(Destination::Themes);
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            let said = format!("{style:?} at {width}");
            paid_drawn::take();
            screen.open(*style, themes, width, height);
            let suggest = paid_drawn::take().remove("suggest-first-themes").flatten();
            let suggest = suggest.unwrap_or_else(|| panic!("{said}: no Suggest ideas"));
            screen
                .cx
                .update(|window, cx| suggest(&ClickEvent::default(), window, cx));
            screen.cx.run_until_parked();
            let way = screen.cx.debug_bounds("way-out-keys").expect("the button");
            assert!(
                way.right() <= kit::fixed(width) && way.bottom() <= kit::fixed(height),
                "{said}: {way:?}"
            );
            press("way-out-keys", &said, screen);
            let shown = screen
                .shell
                .read_with(screen.cx, |shell, cx| shell.settings_for_tests(cx));
            assert_eq!(shown, (SettingsTab::Keys, Some(Provider::Claude)), "{said}");
        }
    }
}

/// A stage says why a paid button did nothing above it: pressed from the
/// foot of the page, the line and its button come into view.
#[gpui_kit::test]
fn a_refusal_said_above_comes_into_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let screen = &mut screen;
    let (width, height) = (crate::MIN_WIDTH, crate::MIN_HEIGHT);
    for style in UiStyle::ALL {
        for (stage, button) in [
            (Stage::Script, "regenerate-script"),
            (Stage::Narration, "generate-narration"),
        ] {
            let said = format!("{style:?}, {stage:?}");
            let away = GuidePlace::Screen(Destination::Costs);
            screen.open(*style, away, width, height);
            screen.open(*style, GuidePlace::Stage(stage), width, height);
            let projects =
                (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
            let scroll =
                projects.read_with(screen.cx, |projects, _| projects.page_scroll_for_tests());
            scroll.set_offset(gpui_kit::point(kit::fixed(0.), -scroll.max_offset().y));
            paid_drawn::take();
            screen.cx.update(|window, _| window.refresh());
            screen.cx.run_until_parked();
            let press = paid_drawn::take().remove(button).flatten();
            let press = press.unwrap_or_else(|| panic!("{said}: no {button}"));
            screen.cx.update(|window, cx| {
                press(&ClickEvent::default(), window, cx);
                window.refresh();
            });
            screen.cx.run_until_parked();
            screen.cx.update(|window, _| window.refresh());
            screen.cx.run_until_parked();
            let way = screen.cx.debug_bounds("way-out-keys").expect("the button");
            assert!(
                way.top() > kit::fixed(0.) && way.bottom() <= kit::fixed(height),
                "{said}: {way:?}"
            );
        }
    }
}

/// Accounts open on the channel of the video that was refused, whichever
/// was picked there before.
#[gpui_kit::test]
fn the_accounts_open_on_the_videos_channel(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let channels: Vec<_> = (bardo.channels().unwrap().into_iter())
        .map(|channel| channel.id)
        .collect();
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let screen = &mut screen;
    let publish = GuidePlace::Stage(Stage::Publish);
    screen.open(UiStyle::Bancada, publish, 1260., 780.);
    let (accounts, projects) = screen.shell.read_with(screen.cx, |shell, _| {
        (shell.accounts_for_tests(), shell.projects_for_tests())
    });
    let of_video = projects.read_with(screen.cx, |projects, _| projects.who_makes_it().0);
    let of_video = of_video.expect("a video of a channel");
    let other = channels.into_iter().find(|channel| *channel != of_video);
    let other = other.expect("two channels");
    accounts.update_in(screen.cx, |accounts, window, cx| {
        accounts.show(other, window, cx)
    });
    screen
        .cx
        .update(|window, cx| crate::guide::follow(WayOut::Accounts, window, cx));
    screen.cx.run_until_parked();
    let shown = accounts.read_with(screen.cx, |accounts, _| accounts.shown_for_tests());
    assert_eq!(shown, Some(of_video));
}

/// The keyboard starts at what the button led to, not at the navigation.
#[gpui_kit::test]
fn a_way_out_takes_the_keyboard_with_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            for (way, part) in [
                (WayOut::Accounts, "accounts-shown"),
                (WayOut::About, "privacy-policy"),
            ] {
                let said = format!("{way:?}, {style:?} at {width}");
                let publish = GuidePlace::Stage(Stage::Publish);
                screen.open(*style, publish, width, height);
                (screen.cx).update(|window, cx| crate::guide::follow(way, window, cx));
                screen.cx.run_until_parked();
                // Drawn twice: the page scrolls to it on the first.
                screen.cx.update(|window, _| window.refresh());
                screen.cx.run_until_parked();
                let there = screen.cx.debug_bounds(part).expect("what it led to");
                assert!(there.top() < kit::fixed(height * 0.6), "{said}: {there:?}");
                let (_, seen) = screen.key("tab", &said);
                let there = screen.cx.debug_bounds(part).unwrap();
                assert!(there.contains(&seen.bounds.center()), "{said}: {there:?}");
            }
        }
    }
}

#[gpui_kit::test]
fn the_editors_line_has_the_button_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let screen = &mut screen;
    for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
        let edit = GuidePlace::Stage(Stage::Edit);
        screen.open(UiStyle::Bancada, edit, width, height);
        screen.shell.update(screen.cx, |shell, cx| {
            shell.say_in_editor_for_tests(Text::CutsMissingKey(Provider::TypeSafe), cx);
        });
        screen.cx.run_until_parked();
        let way = screen.cx.debug_bounds("way-out-keys").expect("the button");
        assert!(way.right() <= kit::fixed(width), "{width}: {way:?}");
        // The light copies being made have the editor read again and again.
        (screen.shell).update(screen.cx, |shell, cx| shell.read_editor_for_tests(cx));
        screen.cx.run_until_parked();
        let still = screen.cx.debug_bounds("way-out-keys");
        assert!(still.is_some(), "{width}: gone as a job moved");
    }
}

/// A sentence with no mark of its own, beside its info mark, in a column
/// narrower than it.
struct Stated;

impl Render for Stated {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut notice = crate::parts::Notice::new(
            "stated",
            Tone::Neutral,
            "Synthetic content",
            "The synthetic content label comes ticked because the cut shows scenes made by AI.",
        );
        let info = gpui_kit::div()
            .size(kit::fixed(20.))
            .debug_selector(|| "info".into());
        notice.info = Some(info.into_any_element());
        gpui_kit::div()
            .w(kit::fixed(240.))
            .child(kit::standing(notice, cx))
    }
}

#[gpui_kit::test]
fn a_sentence_wraps_beside_its_info_mark(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let choices = appearance::Choices::of(&headless::bardo());
        appearance::init(UiStyle::Bancada, choices, cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Stated);
    cx.run_until_parked();
    let info = cx.debug_bounds("info").unwrap();
    assert!(info.right() <= kit::fixed(240.), "{info:?}");
}

/// A refusal of each kind, in a column `0` px wide.
struct Said(f32, Entity<Bardo>);

const EACH_KIND: [Text; 4] = [
    Text::ScriptMissingKey,
    Text::NarrationCheckMissingGoogle,
    Text::PrivacyNotAccepted,
    Text::PostingNoAccounts,
];

impl Render for Said {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.1.read(cx);
        gpui_kit::component::v_flex()
            .w(kit::fixed(self.0))
            .gap_2()
            .children(EACH_KIND.map(|text| kit::said(Tone::Danger, text, bardo, cx)))
    }
}

#[gpui_kit::test]
fn a_refusal_fits_a_narrow_column_and_goes_once_it_is_over(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(
            UiStyle::Bancada,
            appearance::Choices::of(&headless::bardo()),
            cx,
        );
    });
    let bardo = cx.new(|_| headless::bardo());
    let held = bardo.clone();
    let (said, cx) = cx.add_window_view(|_, _| Said(240., held));
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(900.)));
    for &style in UiStyle::ALL {
        cx.update(|_, cx| appearance::restyle(style, cx));
        cx.run_until_parked();
        for way in [
            "way-out-keys",
            "way-out-work",
            "way-out-about",
            "way-out-accounts",
        ] {
            let at = (cx.debug_bounds(way)).unwrap_or_else(|| panic!("{way}, {style:?}"));
            assert!(at.right() <= kit::fixed(240.), "{way}, {style:?}: {at:?}");
        }
    }
    over_once_saved(&bardo, &said, cx);
}

/// A screen that still holds the refusal draws it no more once the key is
/// saved.
fn over_once_saved(bardo: &Entity<Bardo>, said: &Entity<Said>, cx: &mut VisualTestContext) {
    let mut saves = |provider, key: &str| {
        bardo.update(cx, |bardo, _| {
            bardo.save_provider_key(provider, key).unwrap();
        });
        said.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let drawn = |way: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(way).is_some();
        (drawn("way-out-keys", cx), drawn("way-out-work", cx))
    };
    let writes = saves(Provider::Claude, "sk-ant-api03-way-out-0001");
    assert_eq!(writes, (true, true), "the other one still lacks its key");
    let hears = saves(Provider::Gemini, "AIzaSyWayOut0123456789abcdefghijklmnopq");
    assert_eq!(hears, (false, false));
    assert!(cx.debug_bounds("way-out-accounts").is_some());
}

/// Two ways of one place would read as one button twice.
#[test]
fn the_labels_tell_the_ways_apart() {
    let bardo = headless::bardo();
    let ways = [
        WayOut::Keys,
        WayOut::Work,
        WayOut::About,
        WayOut::Accounts,
        WayOut::Narrators,
        WayOut::Channels,
        WayOut::Networks,
        WayOut::Banks,
        WayOut::Dossier,
        WayOut::ThreeD,
    ];
    let labels: BTreeSet<_> = ways.map(|way| kit::words(way.label(), &bardo)).into();
    assert_eq!(labels.len(), ways.len());
}
