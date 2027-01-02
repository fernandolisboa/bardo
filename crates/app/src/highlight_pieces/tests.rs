use std::time::Instant;
use std::time::SystemTime;

use bardo_domain::{
    AspectRatio, AssetSource, BridgeRefusal, CutBasis, Edge, ItemRef, MediaAsset, MediaAssetId,
    MediaAssetRepository, MediaKind, PictureSize, ReadingPart, ReadingRepository,
    TimelineRepository, Track, TranscriptionExtras, min_length,
};
use bardo_media::ffmpeg::ClipSource;

use super::*;
use crate::editor::{PlanMedia, timeline_plan};
use crate::render::tests::{checked, render_all};
use crate::scenes::tests::Harness;
use crate::source_videos::tests::{Videos, add, project as open_project, secs};
use crate::{ClipMedia, ClipShows, EditAction, Editor, LooseVideoDraft};

const OFF: Duration = Duration::ZERO;

struct Setup {
    h: Harness,
    app: Bardo,
    files: Videos,
    /// The source's file.
    path: PathBuf,
    order: PieceOrder,
}

/// A talk of ten minutes, a word a second but every tenth; a highlight of
/// it from about a minute in; and the video it is to be.
fn setup() -> Setup {
    let h = Harness::new();
    let mut app = h.start();
    open_project(&app, "Space");
    let files = Videos::new();
    let path = files.file(&h, "talk.mp4", "a talk", 600);
    let source = add(&mut app, &path);
    let held = app.own_source(source).unwrap();
    let words = (0..600)
        .filter(|at| at % 10 != 9)
        .map(|at| ReadWord {
            text: format!("word{at}"),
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
        provider: bardo_domain::Provider::ElevenLabs,
        model: "scribe_v2".into(),
        told: TranscriptionExtras::default(),
        words,
        sounds: Vec::new(),
    };
    h.db.save_reading_part(held.owner, &held.file.fingerprint, &part)
        .unwrap();
    let highlight = app.mark_highlight(source, secs(60), secs(89)).unwrap();
    let video = app
        .start_loose_video(LooseVideoDraft {
            title: "Sixty seconds in".into(),
            angle: String::new(),
            copy_from: None,
        })
        .unwrap();
    let order = app.piece_order(highlight, video.id).unwrap();
    // The keyframe before the moment asked for is four seconds back.
    *h.media.keyframe_before.lock().unwrap() = secs(4);
    Setup {
        h,
        app,
        files,
        path,
        order,
    }
}

impl Setup {
    fn cut(&self) -> HighlightPiece {
        let piece = self.app.piece_cutter().cut(&self.order, &()).unwrap();
        let kept = self.kept();
        // The database keeps whole milliseconds.
        assert!(piece.made_at >= kept.made_at);
        assert_eq!(
            kept,
            HighlightPiece {
                made_at: kept.made_at,
                ..piece
            }
        );
        kept
    }

    fn kept(&self) -> HighlightPiece {
        let kept = self.h.db.highlight_piece(self.order.project).unwrap();
        kept.unwrap()
    }

    /// The editor on the video, its proxies built.
    fn editor(&self) -> Editor {
        let mut editor = self.app.open_editor(self.order.project).unwrap();
        self.settle(&mut editor);
        editor
    }

    fn settle(&self, editor: &mut Editor) {
        let deadline = Instant::now() + secs(10);
        while editor.view().is_building() {
            assert!(Instant::now() < deadline, "the proxies never settled");
            std::thread::sleep(Duration::from_millis(2));
            self.app.refresh_editor(editor).unwrap();
        }
    }

    /// Four seconds of imported footage in the bin.
    fn footage(&self) -> MediaAsset {
        let id = MediaAssetId::new();
        let asset = MediaAsset {
            id,
            project: self.order.project,
            owner: self.order.owner,
            kind: MediaKind::Video,
            source: AssetSource::Imported,
            file: MediaAsset::file_name(id, "walk.mov"),
            name: "walk.mov".into(),
            duration: secs(4),
            picture: Some(PictureSize::new(1920, 1080)),
            imported_at: SystemTime::now(),
        };
        self.h
            .files
            .write(asset.project, &asset.file, b"walk")
            .unwrap();
        self.h.db.save_media_asset(&asset).unwrap();
        asset
    }
}

fn near(a: Duration, b: Duration) -> bool {
    a.abs_diff(b) < min_length() / 2
}

#[test]
fn a_piece_is_the_highlight_with_seconds_to_spare_and_its_words_on_its_own_clock() {
    let s = setup();
    let stretch = s.order.stretch;
    let piece = s.cut();
    // Asked for twenty seconds before the highlight, it starts at the
    // keyframe four before that.
    assert_eq!(piece.from, stretch.start - secs(24));
    assert_eq!(piece.length, stretch.end - stretch.start + secs(44));
    assert_eq!(piece.stretch.start, secs(24));
    assert_eq!(
        piece.stretch.end - piece.stretch.start,
        stretch.end - stretch.start
    );
    // Every word is where its sound is.
    assert!(piece.words.len() > 50);
    for word in &piece.words {
        let at: u64 = word.text.strip_prefix("word").unwrap().parse().unwrap();
        assert_eq!(word.start + piece.from, secs(at));
        assert!(word.end <= piece.length);
    }
    for file in [&piece.picture, &piece.voice] {
        assert!(s.h.files.exists(s.order.project, file));
    }
}

#[test]
fn a_piece_that_was_not_cut_leaves_nothing_and_the_one_before_stays() {
    let mut s = setup();
    let before = s.cut();
    let files = || {
        let mut built = s.h.media.built.lock().unwrap().clone();
        built.retain(|path| {
            let name = path.file_name().unwrap().to_string_lossy();
            s.h.files.exists(s.order.project, &name)
        });
        built.len()
    };
    assert_eq!(files(), 2);

    s.h.media.failing.lock().unwrap().push("talk.mp4".into());
    let error = s.app.piece_cutter().cut(&s.order, &()).unwrap_err();
    assert!(matches!(error, PieceError::Media(_)), "{error}");
    assert_eq!(files(), 2);
    s.h.media.failing.lock().unwrap().clear();

    // Another file where the one that was read was, then none.
    std::fs::write(&s.path, "another talk").unwrap();
    let error = s.app.piece_cutter().cut(&s.order, &()).unwrap_err();
    assert!(matches!(error, PieceError::OtherFile));
    std::fs::remove_file(&s.path).unwrap();
    let error = s.app.piece_cutter().cut(&s.order, &()).unwrap_err();
    assert!(matches!(error, PieceError::FileAway));
    assert!(!error.to_string().contains("talk"));
    assert_eq!(files(), 2);
    assert!(s.kept() == before);

    // Cut again, the new one takes its place, files and all.
    s.path = s.files.file(&s.h, "talk.mp4", "a talk", 600);
    let after = s.cut();
    assert_ne!(after.id, before.id);
    assert!(!s.h.files.exists(s.order.project, &before.picture));
    assert!(!s.h.files.exists(s.order.project, &before.voice));
    assert!(s.h.files.exists(s.order.project, &after.voice));
}

#[test]
fn what_a_cut_that_never_ended_left_goes_with_the_next_one() {
    let s = setup();
    let before = s.cut();
    let project = s.order.project;
    let write = |name: &str| s.h.files.write(project, name, b"x").unwrap();
    let proxy = format!("proxy-{}.mkv", before.picture);
    let left = [
        "piece-gone.partial.mp4",
        "piece-gone.flac",
        "proxy-piece-gone.mp4.mkv",
    ];
    let cleaned = before.voice.replace(".flac", "-clean.flac");
    let others = [proxy.as_str(), cleaned.as_str(), "narration.mp3"];
    for name in left.into_iter().chain(others) {
        write(name);
    }
    s.app.piece_cutter().sweep(project).unwrap();
    for name in left {
        assert!(!s.h.files.exists(project, name), "{name}");
    }
    for name in others.into_iter().chain([&*before.picture, &*before.voice]) {
        assert!(s.h.files.exists(project, name), "{name}");
    }
}

#[test]
fn of_two_cuts_at_once_the_first_never_keeps_files_that_are_gone() {
    /// Has the whole of another cut made while one is being kept.
    struct Overlap(Setup, std::sync::atomic::AtomicBool);
    impl Monitor for Overlap {
        fn should_stop(&self) -> bool {
            if !self.1.swap(true, std::sync::atomic::Ordering::SeqCst) {
                self.0.cut();
            }
            false
        }
    }
    let overlap = Overlap(setup(), Default::default());
    let s = &overlap.0;
    let error = s.app.piece_cutter().cut(&s.order, &overlap).unwrap_err();
    assert!(matches!(error, PieceError::Cancelled), "{error}");
    let kept = s.kept();
    for file in [&kept.picture, &kept.voice] {
        assert!(s.h.files.exists(s.order.project, file));
    }
}

#[test]
fn a_file_with_less_in_it_than_it_says_makes_no_piece() {
    let s = setup();
    let end = s.order.stretch.end;
    // A last picture that is a little early is no reason to refuse.
    *s.h.media.source_ends.lock().unwrap() = Some(end - secs(1) / 5);
    s.cut();
    let before = s.kept();
    for ends in [end - secs(5), Duration::ZERO] {
        *s.h.media.source_ends.lock().unwrap() = Some(ends);
        let error = s.app.piece_cutter().cut(&s.order, &()).unwrap_err();
        assert!(matches!(error, PieceError::EndsBefore), "{error}");
    }
    assert!(s.kept() == before);
    assert_eq!(
        s.h.files
            .names(s.order.project)
            .iter()
            .filter(|name| name.starts_with("piece-"))
            .count(),
        2
    );
}

#[test]
fn what_the_media_tools_say_names_no_folder_of_the_users() {
    let error = MediaError::Failed {
        program: "ffmpeg".into(),
        status: "exit status: 1".into(),
        log: "/home/me/talk.mp4: bad; /data/v1/piece-a.partial.mp4: full".into(),
    };
    let said = PieceError::media(
        &error,
        Path::new("/home/me/talk.mp4"),
        Some(Path::new("/data/v1")),
    )
    .to_string();
    assert!(!said.contains("/home") && !said.contains("/data"), "{said}");
}

#[test]
fn no_bridge_is_offered_or_put_over_what_a_highlight_says() {
    let s = setup();
    s.cut();
    let mut editor = s.editor();
    editor.seek(secs(10));
    s.app
        .edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF })
        .unwrap();
    let options = s.app.bridge_options(&editor, 1).unwrap();
    assert_eq!(options.refusal, Some(BridgeRefusal::Highlight));
    assert!(options.models.is_empty());
    let timeline = editor.view().timeline.as_ref().unwrap();
    assert_eq!(timeline.bridge_span(1, 4), Err(BridgeRefusal::Highlight));
    assert!(editor.view().voice_is_tied());
}

#[test]
fn a_highlight_opens_in_the_editor_with_no_script_narration_or_scenes() {
    let s = setup();
    let piece = s.cut();
    let mut editor = s.editor();
    let view = editor.view().clone();
    assert_eq!(view.basis, Some(CutBasis::Highlight { piece: piece.id }));
    assert!(view.has_narration && !view.stale && !view.cut_outdated);
    assert!(view.scenes.is_empty() && view.problems().is_empty());
    let [clip] = &view.clips[..] else {
        panic!("one stretch: {:?}", view.clips);
    };
    assert_eq!(clip.shows, ClipShows::Piece);
    assert_eq!((&clip.media, clip.is_clip), (&ClipMedia::Ready, true));
    assert_eq!(clip.start, secs(24));
    assert!(near(
        view.duration(),
        s.order.stretch.end - s.order.stretch.start
    ));

    // Its voice is the narration track: waveform, words and all.
    let voice = view.narration.as_ref().unwrap();
    assert_eq!((&voice.file, voice.duration), (&piece.voice, piece.length));
    assert_eq!(voice.words[0].text, "word60");
    assert_eq!(voice.words.last().unwrap().text, "word88");
    assert!(!view.word_boundaries.is_empty() && !view.captions.is_empty());
    assert!(view.ducking.is_some());

    // The preview reads picture and sound from the same moment.
    editor.play().unwrap();
    let plan = s.h.media.previews().pop().unwrap().plan;
    assert!(matches!(&plan.video[0].source, ClipSource::Piece(_)));
    assert_eq!(plan.video[0].start, plan.audio[0].clips[0].start);
    assert_eq!(plan.audio[0].clips[0].at, Duration::ZERO);
}

#[test]
fn an_edit_moves_picture_and_voice_and_is_undone_saved_and_opened_again() {
    let s = setup();
    s.cut();
    let mut editor = s.editor();
    let first = editor.view().timeline.clone().unwrap();
    let edit = |editor: &mut Editor, action| s.app.edit(editor, action).unwrap();

    editor.seek(Duration::from_millis(9_500));
    edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF });
    editor.seek(Duration::from_millis(13_500));
    edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF });
    editor.select(Some(ItemRef::video(1)));
    edit(&mut editor, EditAction::DeleteSelection);
    let cut = editor.view().timeline.clone().unwrap();
    assert_eq!((cut.video().len(), cut.narration().len()), (2, 2));
    for (picture, voice) in cut.video().iter().zip(cut.narration()) {
        assert_eq!(
            (picture.at, picture.start, picture.duration),
            (voice.at, voice.start, voice.duration)
        );
    }
    // The words cut away are neither said nor captioned.
    let said: Vec<&str> = editor.view().narration.as_ref().unwrap().words[8..12]
        .iter()
        .map(|word| word.text.as_str())
        .collect();
    assert_eq!(said, ["word68", "word74", "word75", "word76"]);

    // The end moves out into the seconds to spare, with its words.
    let end = cut.duration();
    edit(
        &mut editor,
        EditAction::Trim {
            item: ItemRef::narration(1),
            edge: Edge::End,
            to: end + secs(5),
            reach: OFF,
        },
    );
    assert!(near(editor.view().duration(), end + secs(5)));
    let words = &editor.view().narration.as_ref().unwrap().words;
    assert!(words.iter().any(|word| word.text == "word92"));

    // So does the start of the first, though no time comes before it: as
    // far as the piece goes, pulled by its picture or by its voice.
    let (end, spare) = (cut.duration() + secs(5), cut.video()[0].start);
    assert!(!spare.is_zero());
    let by = spare + secs(30);
    for item in [ItemRef::video(0), ItemRef::narration(0)] {
        let grown = editor.lengthen_preview(item, by);
        assert_eq!(
            grown,
            Some((Duration::ZERO, cut.video()[0].duration + spare))
        );
        edit(&mut editor, EditAction::Lengthen { item, by });
        let longer = editor.view().timeline.clone().unwrap();
        assert!(near(longer.duration(), end + spare));
        for first in [
            (longer.video()[0].at, longer.video()[0].start),
            (longer.narration()[0].at, longer.narration()[0].start),
        ] {
            assert_eq!(first, (Duration::ZERO, Duration::ZERO));
        }
        edit(&mut editor, EditAction::Undo);
    }

    // Imported footage between the two is silent, and the voice waits.
    let footage = s.footage();
    s.app.refresh_editor(&mut editor).unwrap();
    s.settle(&mut editor);
    editor.seek(secs(10));
    let track = Track::Video;
    edit(
        &mut editor,
        EditAction::Place {
            asset: footage.id,
            track,
        },
    );
    s.settle(&mut editor);
    let cut = editor.view().timeline.clone().unwrap();
    assert_eq!((cut.video().len(), cut.narration().len()), (3, 2));
    assert_eq!(cut.narration()[1].at, cut.video()[2].at);

    // Opened again it is as it was left, and undone it is as it began.
    let again = s.editor();
    assert_eq!(again.view().timeline, editor.view().timeline);
    assert!(!again.cut_reset());
    while editor.can_undo() {
        edit(&mut editor, EditAction::Undo);
    }
    assert_eq!(editor.view().timeline, Some(first));
}

#[test]
fn stretches_that_meet_cross_over_in_what_is_rendered() {
    let s = setup();
    let piece = s.cut();
    let mut editor = s.editor();
    for at in [10, 14] {
        editor.seek(secs(at));
        s.app
            .edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF })
            .unwrap();
    }
    let plan = |editor: &Editor| {
        timeline_plan(
            editor.view(),
            s.h.files.as_ref(),
            AspectRatio::Vertical,
            PlanMedia::Originals,
        )
        .unwrap()
    };
    // Split and nothing else, the voice goes on as one.
    assert_eq!(plan(&editor).video.len(), 3);
    assert_eq!(plan(&editor).audio[0].clips.len(), 1);

    editor.select(Some(ItemRef::video(1)));
    s.app
        .edit(&mut editor, EditAction::DeleteSelection)
        .unwrap();
    let plan = plan(&editor);
    let picture = s.h.files.path(s.order.project, &piece.picture);
    assert!(
        plan.video
            .iter()
            .all(|clip| clip.source == ClipSource::Piece(picture.clone()))
    );
    let [before, after] = &plan.audio[0].clips[..] else {
        panic!("two stretches");
    };
    assert!(after.at < before.at + before.duration);
    assert_eq!(before.fade_out, after.fade_in);
    assert!(!after.fade_in.is_zero());
    // What is heard is still what is seen.
    assert_eq!(after.start - after.at, plan.video[1].start - secs(10));
}

#[test]
fn a_piece_cut_again_starts_the_cut_over_in_its_shape_and_says_so() {
    let s = setup();
    s.cut();
    let mut editor = s.editor();
    s.app
        .edit(&mut editor, EditAction::SetAspect(AspectRatio::Landscape))
        .unwrap();
    s.app
        .edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF })
        .unwrap_err();
    editor.seek(secs(5));
    s.app
        .edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF })
        .unwrap();
    let after = s.cut();
    // The edit aimed at the cut before does not reach the new one.
    editor.seek(secs(8));
    s.app
        .edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF })
        .unwrap();
    assert!(editor.cut_reset());
    assert_eq!(editor.view().clips.len(), 1);
    assert_eq!(editor.aspect(), AspectRatio::Landscape);
    let saved = s.h.db.saved_timeline(s.order.project).unwrap().unwrap();
    assert_eq!(saved.basis, CutBasis::Highlight { piece: after.id });
}

#[test]
fn a_highlight_is_checked_rendered_and_out_of_date_once_it_changes() {
    let s = setup();
    s.cut();
    let review = checked(&s.app, s.order.project);
    assert!(review.gates.is_empty(), "{:?}", review.gates);
    assert_eq!(review.cut.missing_media, 0);
    render_all(&s.app, s.order.project);
    let calls = s.h.media.renders();
    assert!(!calls.is_empty());
    for call in &calls {
        assert!(matches!(&call.plan.video[0].source, ClipSource::Piece(_)));
    }
    let review = checked(&s.app, s.order.project);
    assert!(review.targets.iter().any(|target| target.last_current));

    let mut editor = s.editor();
    editor.seek(secs(5));
    s.app
        .edit(&mut editor, EditAction::SplitAtPlayhead { reach: OFF })
        .unwrap();
    editor.select(Some(ItemRef::video(0)));
    s.app
        .edit(&mut editor, EditAction::DeleteSelection)
        .unwrap();
    let review = checked(&s.app, s.order.project);
    assert!(review.targets.iter().all(|target| !target.last_current));
}

#[test]
fn a_piece_file_that_is_gone_is_named_and_holds_the_render() {
    for voice in [false, true] {
        let s = setup();
        let piece = s.cut();
        let gone = if voice { piece.voice } else { piece.picture };
        s.h.files.remove(s.order.project, &gone).unwrap();
        let editor = s.app.open_editor(s.order.project).unwrap();
        let problems = editor.view().problems();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].shows, ClipShows::Piece);
        assert_eq!(problems[0].file, Some(gone));
        let review = checked(&s.app, s.order.project);
        assert_eq!(review.cut.missing_media, 1);
    }
}
