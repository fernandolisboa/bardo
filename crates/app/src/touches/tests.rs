//! A highlight's text and rhythm from the outside: switched on and off on a
//! made one, in the file of each network, in the posts, and in what the
//! next ones are made with. What each does to the words is tested in the
//! domain, over fixed words. The opening line of narrated videos (#863) is
//! at the end.

use std::time::Duration;

use bardo_domain::{
    BatchOptions, HighlightOptions, MakingGoal, Network, NetworkAccountDraft, OpeningLine,
    Provider, ReadWord, ReadingPart, ReadingRepository as _, SourceRange, TranscriptionExtras,
    VideoMetadataDraft, VideoProjectId,
};

use super::*;
use crate::highlight_videos::tests::{Setup, in_a_channel, loose};
use crate::render::tests::render_all;
use crate::scenes::tests::Harness;
use crate::source_videos::tests::secs;
use crate::{BudgetConsent, EditAction};

const ALL: TouchChoice = TouchChoice {
    opening: OpeningLine::Start,
    progress_bar: true,
    mark: true,
    end_card: true,
    masks: true,
    pauses: true,
    fillers: true,
    // One marked by hand has no line to open on.
    strongest: false,
    two_windows: true,
    closer: true,
};

/// The whole source heard, a word a second, with an *um* at 70, a word to
/// cover at 75 and nobody speaking from 80 to 82.
fn hear(s: &Setup) {
    let source = s.app.own_source(s.source).unwrap();
    let words = (0..600)
        .filter(|at| !(80..82).contains(at))
        .map(|at| ReadWord {
            text: match at {
                70 => "um,".into(),
                75 => "Darned".into(),
                _ => format!("word{at}"),
            },
            start: secs(at),
            end: secs(at + 1),
            speaker: Some(1),
        })
        .collect();
    let part = ReadingPart {
        range: SourceRange {
            start: Duration::ZERO,
            end: secs(600),
        },
        provider: Provider::ElevenLabs,
        model: "scribe_v2".into(),
        told: TranscriptionExtras::default(),
        words,
        sounds: Vec::new(),
    };
    s.h.db
        .save_reading_part(source.owner, &source.file.fingerprint, &part)
        .unwrap();
}

fn covers(s: &Setup, words: &[&str]) {
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    s.app.save_word_list(WordList::Masked, &words).unwrap();
}

/// A picture that differs from another by its width.
fn logo(width: u32) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(width.to_be_bytes());
    png.extend(64_u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0]);
    png
}

/// Gives the channel a mark `width` wide.
fn marks(s: &Setup, width: u32) -> ChannelId {
    let channel = s.app.channels().unwrap().remove(0).id;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("logo.png");
    std::fs::write(&path, logo(width)).unwrap();
    s.app.set_channel_mark(channel, &path).unwrap();
    channel
}

fn chosen(s: &Setup, video: VideoProjectId, choice: &TouchChoice) {
    let mut editor = s.app.open_editor(video).unwrap();
    s.app.choose_touches(&mut editor, choice).unwrap();
}

fn on(s: &Setup, video: VideoProjectId) -> TouchChoice {
    s.stage(video).touches
}

#[test]
fn each_option_goes_on_and_off_on_a_made_highlight_and_the_rest_of_the_cut_stays() {
    let s = in_a_channel();
    hear(&s);
    covers(&s, &["darn*"]);
    marks(&s, 200);
    let video = s.make();
    let mut editor = s.app.open_editor(video).unwrap();
    // The user's own cut, before any of them.
    editor.seek(secs(20));
    let reach = Duration::ZERO;
    s.app
        .edit(&mut editor, EditAction::SplitAtPlayhead { reach })
        .unwrap();
    let before = editor.view().timeline.clone().unwrap();
    assert_eq!(before.touches().choice(), TouchChoice::default());

    let one = |set: fn(&mut TouchChoice)| {
        let mut choice = TouchChoice::default();
        set(&mut choice);
        choice
    };
    for choice in [
        one(|choice| choice.opening = OpeningLine::Throughout),
        one(|choice| choice.progress_bar = true),
        one(|choice| choice.mark = true),
        one(|choice| choice.end_card = true),
        one(|choice| choice.masks = true),
        one(|choice| choice.pauses = true),
        one(|choice| choice.fillers = true),
        ALL,
    ] {
        s.app.choose_touches(&mut editor, &choice).unwrap();
        let after = editor.view().timeline.clone().unwrap();
        assert_eq!(after.touches().choice(), choice);
        assert_eq!(on(&s, video), choice, "saved with the cut");
        let plan = editor.preview_plan().unwrap();
        assert_eq!(plan.extras.bar.is_some(), choice.progress_bar);
        assert_eq!(plan.extras.mark.is_some(), choice.mark);
        assert_eq!(plan.extras.end_card.is_some(), choice.end_card);
        assert_eq!(plan.extras.tones.len(), usize::from(choice.masks));

        s.app
            .choose_touches(&mut editor, &TouchChoice::default())
            .unwrap();
        let off = editor.view().timeline.clone().unwrap();
        assert_eq!(off.video(), before.video(), "{choice:?}");
        assert_eq!(off.duration(), before.duration());

        // One edit each: two steps back is where it all began.
        s.app.edit(&mut editor, EditAction::Undo).unwrap();
        let undone = editor.view().timeline.clone().unwrap();
        assert_eq!(undone.touches().choice(), choice);
        assert_eq!(undone.video(), after.video());
        s.app.edit(&mut editor, EditAction::Undo).unwrap();
        let first = editor.view().timeline.clone().unwrap();
        assert_eq!(first.touches().choice(), TouchChoice::default());
        assert_eq!(first.video(), before.video());
    }
}

#[test]
fn tiktoks_file_goes_without_the_mark_and_the_end_card_and_the_others_have_both() {
    let s = in_a_channel();
    let channel = s.app.channels().unwrap().remove(0).id;
    for network in [Network::YouTube, Network::TikTok] {
        s.app
            .add_network_account(
                channel,
                network,
                NetworkAccountDraft {
                    handle: "archives".into(),
                    ..NetworkAccountDraft::default()
                },
            )
            .unwrap();
    }
    hear(&s);
    covers(&s, &["darn*"]);
    marks(&s, 200);
    let video = s.make();
    chosen(&s, video, &ALL);
    render_all(&s.app, video);
    crate::stage_videos::tests::plays_what_was_rendered(&s.app, video, |network| {
        s.rendered(network)
    });
    let (whole, bare) = (s.rendered(Network::YouTube), s.rendered(Network::TikTok));
    assert!(whole.extras.mark.is_some() && whole.extras.end_card.is_some());
    assert!(bare.extras.mark.is_none() && bare.extras.end_card.is_none());
    assert_eq!(
        whole.duration(),
        bare.duration() + bardo_domain::END_CARD_TIME
    );
    // What is no mark is in both.
    for plan in [&whole, &bare] {
        assert!(plan.extras.bar.is_some());
        assert_eq!(plan.extras.tones.len(), 1);
    }
    let review = crate::render::tests::checked(&s.app, video);
    for target in review.targets.iter().filter(|target| target.last.is_some()) {
        assert_eq!(target.bare, target.network == Network::TikTok);
        assert!(target.last_current, "{}", target.network);
    }
    // A bar changed makes both old; a card, only the one that has it.
    chosen(
        &s,
        video,
        &TouchChoice {
            end_card: false,
            ..ALL
        },
    );
    let review = crate::render::tests::checked(&s.app, video);
    for target in review.targets.iter().filter(|target| target.last.is_some()) {
        let bare = target.network == Network::TikTok;
        assert_eq!(target.last_current, bare, "{}", target.network);
    }
}

#[test]
fn a_masked_word_is_covered_in_every_post_and_what_was_written_is_kept() {
    let s = in_a_channel();
    hear(&s);
    covers(&s, &["saves", "money", "darn*"]);
    let video = s.make();
    chosen(
        &s,
        video,
        &TouchChoice {
            masks: true,
            ..TouchChoice::default()
        },
    );
    render_all(&s.app, video);
    s.write_posts(video);
    // The model that writes them never reads the word.
    let sent = s.h.text.requests().pop().unwrap();
    assert!(!sent.prompt.contains("Darned"), "{}", sent.prompt);
    assert!(sent.prompt.contains("D*****"), "{}", sent.prompt);

    let post = |network| s.target(video, network).metadata.clone().unwrap();
    let shown = post(Network::YouTube);
    assert_eq!(shown.title(), "Nobody s**** first");
    assert!(shown.tags().is_empty(), "a tag cannot be half covered");
    let text = s.post(video, Network::YouTube);
    assert!(text.contains("M****, honestly"), "{text}");
    assert!(text.contains("https://www.youtube.com/watch?v=abcdefghijk"));

    // Changing the description alone leaves the rest as it was written.
    s.app
        .edit_metadata(
            video,
            Network::YouTube,
            VideoMetadataDraft {
                title: shown.title().to_owned(),
                description: "Money talks.".into(),
                tags: shown.tags().to_vec(),
            },
        )
        .unwrap();
    assert_eq!(post(Network::YouTube).description(), "M**** talks.");
    let kept = s.app.exports.video_metadata(video).unwrap();
    let kept = kept
        .iter()
        .find(|post| post.network == Network::YouTube)
        .unwrap();
    assert_eq!(kept.title(), "Nobody saves first");
    assert_eq!(kept.description(), "Money talks.");
    assert_eq!(kept.tags(), ["money"]);

    chosen(&s, video, &TouchChoice::default());
    let shown = post(Network::YouTube);
    assert_eq!(shown.title(), "Nobody saves first");
    assert_eq!(shown.tags(), ["money"]);
}

#[test]
fn a_batch_makes_them_with_the_lists_and_the_mark_of_now_and_those_made_keep_theirs() {
    let s = in_a_channel();
    hear(&s);
    covers(&s, &["darn*"]);
    let channel = marks(&s, 100);
    let home = s.app.highlight_home(s.source).unwrap();
    assert_eq!(home.channel, Some(channel));
    let fillers = WordList::Fillers(home.language);
    s.app
        .save_word_list(fillers, &["word71".to_owned()])
        .unwrap();
    assert!(s.app.word_list_is_changed(fillers).unwrap());

    let mut batch = BatchOptions {
        goal: MakingGoal::Edit,
        ..BatchOptions::default()
    };
    batch.options.touches = ALL;
    s.keep(1);
    s.app
        .start_batch(s.source, &batch, true, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let video = s.made()[0].project;
    assert_eq!(on(&s, video), ALL);
    let first = s.app.highlight_touches(video).unwrap();
    assert_eq!(first.masked.as_deref(), Some(&["darn*".to_owned()][..]));
    assert_eq!(first.fillers.as_deref(), Some(&["word71".to_owned()][..]));
    let mark = first.mark.clone().unwrap();
    assert!(s.app.files.exists(video, &mark));
    // The channel remembers.
    let offered = s.app.batch_options(s.source).unwrap();
    assert_eq!(offered.options.touches, ALL);

    covers(&s, &["other"]);
    marks(&s, 300);
    s.app.save_word_list(fillers, &fillers.first()).unwrap();
    assert!(!s.app.word_list_is_changed(fillers).unwrap());
    assert_eq!(s.app.highlight_touches(video).unwrap(), first);

    // In the editor the user gives them to this one.
    let mut editor = s.app.open_editor(video).unwrap();
    s.app.take_word_list(&mut editor, WordList::Masked).unwrap();
    s.app.take_word_list(&mut editor, fillers).unwrap();
    s.app.take_channel_mark(&mut editor).unwrap();
    s.app
        .set_opening_line(&mut editor, "  Read  this ")
        .unwrap();
    let now = s.app.highlight_touches(video).unwrap();
    assert_eq!(now.masked.as_deref(), Some(&["other".to_owned()][..]));
    assert_eq!(now.fillers, Some(fillers.first()));
    assert_eq!(now.line, "Read this");
    assert_ne!(now.mark.as_ref(), Some(&mark));
    assert!(s.app.files.exists(video, now.mark.as_ref().unwrap()));
}

#[test]
fn a_single_highlight_is_made_as_a_first_batch_until_the_channel_remembers_one() {
    let s = in_a_channel();
    hear(&s);
    // One made alone is remembered by nobody: the next is a first again.
    for start in [60, 120] {
        let id = s
            .app
            .mark_highlight(s.source, secs(start), secs(start + 30))
            .unwrap();
        s.app.reword_highlight(id, "One", "Who saves?").unwrap();
        let video = s.app.make_highlight(id, false, BudgetConsent::Ask).unwrap();
        s.wait(video);
        assert_eq!(on(&s, video), HighlightOptions::first(false).touches);
        let touches = s.app.highlight_touches(video).unwrap();
        assert_eq!(touches.line, "Who saves?");
    }

    let mut batch = BatchOptions {
        goal: MakingGoal::Edit,
        ..BatchOptions::default()
    };
    batch.options.touches = ALL;
    s.keep(1);
    s.app
        .start_batch(s.source, &batch, true, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let id = s
        .app
        .mark_highlight(s.source, secs(300), secs(330))
        .unwrap();
    s.app.reword_highlight(id, "Later", "Who saves?").unwrap();
    let video = s.app.make_highlight(id, false, BudgetConsent::Ask).unwrap();
    s.wait(video);
    assert_eq!(on(&s, video), TouchChoice::default());
}

#[test]
fn a_video_of_no_channel_has_no_mark_and_no_end_card() {
    let s = loose();
    hear(&s);
    let video = s.make();
    chosen(&s, video, &ALL);
    assert_eq!(
        on(&s, video),
        TouchChoice {
            mark: false,
            end_card: false,
            ..ALL
        }
    );
}

#[test]
fn a_file_that_is_no_picture_is_refused_as_a_mark_and_the_old_one_stays() {
    let s = in_a_channel();
    let channel = marks(&s, 100);
    let folder = tempfile::tempdir().unwrap();
    let notes = folder.path().join("notes.png");
    std::fs::write(&notes, "not a picture").unwrap();
    for path in [notes, folder.path().join("nowhere.png")] {
        let refused = s.app.set_channel_mark(channel, &path).unwrap_err();
        assert_eq!(refused.message(), Text::TouchesMarkRefused);
    }
    assert_eq!(s.app.channel_mark(channel).unwrap().unwrap(), logo(100));
    s.app.remove_channel_mark(channel).unwrap();
    assert_eq!(s.app.channel_mark(channel).unwrap(), None);
}

/// The idea's first line of every narrated video below.
const LINE: &str = "Nobody heard the darned probe.";

/// A narrated video whose idea opens on `line`, drawn, beside another one of
/// the same channel, which makes long videos.
fn narrated(h: &Harness, app: &Bardo, line: &str, format: Option<VideoFormat>) -> VideoProject {
    let beside = crate::scenes::tests::project(app);
    let mut theme = bardo_domain::Theme::suggested(
        app.profile().id,
        beside.channel.unwrap(),
        beside.niche.clone(),
        bardo_domain::ThemeIdea::opening_with("The second probe", "", line).unwrap(),
        std::time::SystemTime::now(),
        0,
        None,
    );
    let project = theme.approve(std::time::SystemTime::now()).unwrap();
    app.themes.start_project(&theme, &project).unwrap();
    h.draw(app, &project);
    app.set_project_format(project.id, format).unwrap()
}

/// Opened, its proxies built: until then the preview shows black.
fn open(app: &Bardo, video: &VideoProject) -> Editor {
    let mut editor = app.open_editor(video.id).unwrap();
    let deadline = std::time::Instant::now() + secs(10);
    loop {
        app.refresh_editor(&mut editor).unwrap();
        if !editor.view().is_building() {
            return editor;
        }
        assert!(std::time::Instant::now() < deadline, "never settled");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// What the preview plays. The stills' depth maps come when they are ready,
/// so they are left out of what is compared.
fn played(editor: &Editor) -> bardo_media::ffmpeg::RenderPlan {
    let mut plan = editor.preview_plan().unwrap();
    for clip in &mut plan.video {
        clip.depth = None;
    }
    plan
}

fn opening(editor: &Editor) -> (OpeningLine, String) {
    let touches = editor.view().timeline.as_ref().unwrap().touches();
    (touches.opening, touches.line.clone())
}

/// What the cut draws over the picture beside its captions.
fn drawn(editor: &Editor) -> Vec<String> {
    (played(editor).credits.into_iter())
        .map(|text| text.lines.join(" "))
        .collect()
}

fn opens(opening: OpeningLine) -> TouchChoice {
    TouchChoice {
        opening,
        ..TouchChoice::default()
    }
}

#[test]
fn a_new_short_opens_on_its_ideas_first_line_and_off_is_one_undo() {
    let h = Harness::new();
    let app = h.start();
    let video = narrated(&h, &app, LINE, Some(VideoFormat::Short));
    app.save_word_list(WordList::Masked, &["darned".into()])
        .unwrap();
    let mut editor = open(&app, &video);
    assert!(editor.view().takes_an_opening_line());
    assert_eq!(opening(&editor), (OpeningLine::Start, LINE.into()));
    let shown = drawn(&editor);
    assert_eq!(shown.len(), 1);
    assert!(shown[0].starts_with("Nobody heard the d"), "{shown:?}");
    assert!(!shown[0].contains("darned"), "covered: {shown:?}");
    let first = played(&editor);

    app.choose_touches(&mut editor, &opens(OpeningLine::Off))
        .unwrap();
    assert!(drawn(&editor).is_empty());
    // The words stay for when it comes back on.
    assert_eq!(opening(&editor), (OpeningLine::Off, LINE.into()));
    // Off holds: the cut is the user's now.
    assert_eq!(opening(&open(&app, &video)).0, OpeningLine::Off);
    app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(played(&editor), first);

    // A cut that starts over on another narration keeps what was chosen.
    app.choose_touches(&mut editor, &opens(OpeningLine::Throughout))
        .unwrap();
    app.set_opening_line(&mut editor, "It answered once.")
        .unwrap();
    crate::scenes::tests::narrate_again(&h, &app, &video, secs(4));
    let editor = open(&app, &video);
    assert_eq!(
        opening(&editor),
        (OpeningLine::Throughout, "It answered once.".into())
    );
}

#[test]
fn a_video_from_before_a_long_one_and_one_without_a_line_start_without_it() {
    let h = Harness::new();
    let app = h.start();
    let short = narrated(&h, &app, LINE, Some(VideoFormat::Short));
    let on = played(&open(&app, &short));
    // As the migration leaves the videos that exist.
    h.db.execute_for_tests(&format!(
        "UPDATE video_project SET opening_text = 0 WHERE id = '{}'",
        short.id
    ))
    .unwrap();
    let mut editor = open(&app, &short);
    assert_eq!(opening(&editor), (OpeningLine::Off, String::new()));
    let before = played(&editor);
    let mut without = on;
    without.credits.clear();
    assert_eq!(before, without, "all else is as it was");

    // Turned on by hand it takes the idea's line.
    app.choose_touches(&mut editor, &opens(OpeningLine::Start))
        .unwrap();
    assert_eq!(opening(&editor), (OpeningLine::Start, LINE.into()));

    let long = narrated(&h, &app, LINE, None);
    let editor = open(&app, &long);
    assert!(editor.view().takes_an_opening_line());
    assert_eq!(opening(&editor), (OpeningLine::Off, String::new()));

    let silent = narrated(&h, &app, "", Some(VideoFormat::Short));
    let mut editor = open(&app, &silent);
    assert_eq!(opening(&editor), (OpeningLine::Off, String::new()));
    // What is typed first shows from then on, shortened to what fits.
    let long_line = "It answered once and then never again, ".repeat(5);
    app.set_opening_line(&mut editor, &long_line).unwrap();
    let (when, line) = opening(&editor);
    assert_eq!(when, OpeningLine::Start);
    assert_eq!(line, opening_text(&long_line));
    app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(opening(&editor), (OpeningLine::Off, String::new()));
}

#[test]
fn a_new_short_that_opens_on_a_scene_with_text_starts_without_it_and_says_why() {
    let h = Harness::new();
    let app = h.start();
    let video = narrated(&h, &app, LINE, Some(VideoFormat::Short));
    let composed = |position: usize| {
        h.db.execute_for_tests(&format!(
            "UPDATE scene SET kind = 'drawn';
             UPDATE scene SET kind = 'composed', composition = '{{\"format\":1,\"design\":\"title\",\"title\":\"1969\"}}'
             WHERE position = {position}"
        ))
        .unwrap();
    };
    composed(0);
    let mut editor = app.open_editor(video.id).unwrap();
    assert_eq!(opening(&editor), (OpeningLine::Off, LINE.into()));
    assert!(!editor.view().opening_meets_text());
    app.choose_touches(&mut editor, &opens(OpeningLine::Start))
        .unwrap();
    assert!(editor.view().opening_meets_text());
    assert_eq!(opening(&editor), (OpeningLine::Start, LINE.into()));
}

#[test]
fn a_cut_already_made_does_not_change() {
    let h = Harness::new();
    let app = h.start();
    let video = narrated(&h, &app, LINE, Some(VideoFormat::Short));
    h.db.execute_for_tests(&format!(
        "UPDATE video_project SET opening_text = 0 WHERE id = '{}'",
        video.id
    ))
    .unwrap();
    let mut editor = open(&app, &video);
    app.edit(
        &mut editor,
        EditAction::SetAspect(bardo_domain::AspectRatio::Landscape),
    )
    .unwrap();
    let before = played(&editor);
    // Even were the video a new one, its saved cut is what plays.
    h.db.execute_for_tests(&format!(
        "UPDATE video_project SET opening_text = 1 WHERE id = '{}'",
        video.id
    ))
    .unwrap();
    let editor = open(&app, &video);
    assert_eq!(played(&editor), before);
    assert!(before.credits.is_empty());
}
