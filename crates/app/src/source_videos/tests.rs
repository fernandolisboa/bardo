use bardo_domain::{
    ChannelDraft, ContentLanguage, Country, ProjectColor, ProjectDraft, ProjectRepository,
    SHORTEST_SOURCE,
};
use bardo_media::ffmpeg::{AudioStream, FileTags, MediaInfo, VideoStream};

use super::*;
use crate::scenes::tests::Harness;

pub(crate) const HOUR: u64 = 3600;
const LINK: &str = "https://vimeo.com/76979871";

pub(crate) fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

pub(crate) fn project(app: &Bardo, name: &str) -> ProjectId {
    app.create_project(ProjectDraft {
        name: name.into(),
        color: ProjectColor::Teal,
    })
    .unwrap()
    .id
}

fn found(author: &str, title: &str) -> CreditFound {
    CreditFound {
        author: Some(author.into()),
        title: Some(title.into()),
        address: Some(LINK.into()),
    }
}

/// Video files on this computer, removed with the folder they are in.
pub(crate) struct Videos(tempfile::TempDir);

impl Videos {
    pub(crate) fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    /// A file holding `contents` that probes as a video of `length`
    /// seconds.
    pub(crate) fn file(&self, h: &Harness, name: &str, contents: &str, length: u64) -> PathBuf {
        let path = self.0.path().join(name);
        std::fs::write(&path, contents).unwrap();
        self.known(h, &path, |_| {}, length);
        path
    }

    fn known(&self, h: &Harness, path: &Path, change: fn(&mut MediaInfo), length: u64) {
        let mut info = MediaInfo {
            duration: secs(length),
            video: Some(VideoStream {
                codec: "h264".into(),
                width: 1920,
                height: 1080,
                frame_rate: (30, 1),
            }),
            audio: Some(AudioStream {
                codec: "aac".into(),
                sample_rate: 48_000,
                channels: 2,
            }),
        };
        change(&mut info);
        h.media
            .reference_videos
            .lock()
            .unwrap()
            .insert(path.to_owned(), info);
    }
}

fn tag(h: &Harness, path: &Path, title: &str, artist: &str) {
    h.media.tags.lock().unwrap().insert(
        path.to_owned(),
        FileTags {
            title: Some(title.into()),
            artist: Some(artist.into()),
            address: None,
        },
    );
}

/// Adds the file at `path` as a source, as the form does.
pub(crate) fn add(app: &mut Bardo, path: &Path) -> SourceVideoId {
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(path).unwrap());
    app.save_source_video(&form).unwrap()
}

fn origin(form: &SourceVideoForm, field: CreditField) -> Option<(&str, CreditOrigin)> {
    form.credit()
        .get(field)
        .map(|held| (held.text.as_str(), held.origin))
}

#[test]
fn a_source_is_kept_with_its_file_where_it_is() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "long-talk.mp4", "a talk", 2 * HOUR);
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();

    let id = add(&mut app, &path);
    let rows = app.source_videos().unwrap();
    assert_eq!(
        rows,
        [SourceVideoRow {
            id,
            title: "long-talk.mp4".into(),
            author: String::new(),
            credited: false,
            length: secs(2 * HOUR),
            path: Some(path.clone()),
            reading: SourceReadingState::NotRead,
            finding: false,
            suggested: 0,
            awaits_file: false,
            silent: false,
        }]
    );
    // Nothing was copied, changed or left beside it.
    assert_eq!(std::fs::read(&path).unwrap(), b"a talk");
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        before
    );
    assert_eq!(std::fs::read_dir(files.0.path()).unwrap().count(), 1);
    assert!(h.credit_lookup.asked.lock().unwrap().is_empty());

    app.remove_source_video(id).unwrap();
    assert!(app.source_videos().unwrap().is_empty());
    assert!(path.is_file(), "its file is the user's");
}

#[test]
fn each_project_and_no_project_list_their_own() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    let listed = |app: &Bardo| -> Vec<SourceVideoId> {
        app.source_videos()
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect()
    };

    // With nothing open there is nowhere to keep one.
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(&path).unwrap());
    assert!(matches!(
        app.save_source_video(&form),
        Err(SourceVideoError::NoProject)
    ));
    assert!(listed(&app).is_empty());

    project(&app, "Space");
    let space = add(&mut app, &path);
    let sea = project(&app, "Sea");
    assert!(listed(&app).is_empty());
    let other = add(&mut app, &path);
    app.open_loose_videos().unwrap();
    assert!(listed(&app).is_empty());
    assert!(app.source_channels().unwrap().is_empty());
    let loose = add(&mut app, &path);
    assert_eq!(listed(&app), [loose]);
    app.switch_project(sea).unwrap();
    assert_eq!(listed(&app), [other]);
    // One saved from a form opened before the switch stays where it was.
    let form = app.source_video_form(space).unwrap();
    app.save_source_video(&form).unwrap();
    assert_eq!(listed(&app), [other]);
}

#[test]
fn a_credit_the_user_cleared_does_not_come_back() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    tag(&h, &path, "Encoder output 1", "Someone");
    let worker = app.source_worker();
    let mut form = app.new_source_video();
    form.set_file(worker.inspect(&path).unwrap());
    form.type_credit(CreditField::Title, "");
    let id = app.save_source_video(&form).unwrap();
    // The list falls back to the file's name.
    assert_eq!(app.source_videos().unwrap()[0].title, "talk.mp4");

    let mut again = app.source_video_form(id).unwrap();
    assert_eq!(again.credit(), form.credit());
    again.set_file(worker.inspect(&path).unwrap());
    assert_eq!(origin(&again, CreditField::Title), None);
    app.locate_source_video(id, worker.inspect(&path).unwrap(), true)
        .unwrap();
    assert_eq!(app.source_videos().unwrap()[0].title, "talk.mp4");
    // A link given after is asked, and may name it.
    let link = again.set_link(LINK).unwrap();
    again.answered(&link, &found("Another", "The talk"));
    assert_eq!(
        origin(&again, CreditField::Title),
        Some(("The talk", CreditOrigin::Link))
    );
}

#[test]
fn a_file_that_cannot_be_a_source_says_why() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let worker = app.source_worker();
    let message = |path: &Path| worker.inspect(path).unwrap_err().message();

    let path = files.file(&h, "a.mp4", "a", HOUR);
    files.known(&h, &path, |info| info.video = None, HOUR);
    assert_eq!(message(&path), Text::SourceNoPicture);
    files.known(&h, &path, |info| info.audio = None, HOUR);
    let silent = worker.inspect(&path).unwrap();
    assert!(silent.is_silent(), "its moments are found by the picture");
    files.known(&h, &path, |_| {}, SHORTEST_SOURCE.as_secs() - 1);
    assert_eq!(message(&path), Text::SourceTooShort);
    files.known(&h, &path, |_| {}, 0);
    assert_eq!(message(&path), Text::SourceNotAVideo);
    files.known(&h, &path, |_| {}, SHORTEST_SOURCE.as_secs());
    assert!(worker.inspect(&path).is_ok());

    let text = files.0.path().join("notes.txt");
    std::fs::write(&text, "notes").unwrap();
    assert_eq!(message(&text), Text::SourceNotAVideo);
    // Errors reach the log: they do not say where the file is.
    let error = worker.inspect(&text).unwrap_err().to_string();
    assert!(!error.contains(&*text.to_string_lossy()), "{error}");
    assert_eq!(message(files.0.path()), Text::SourceNotAVideo);
    assert_eq!(
        message(&files.0.path().join("gone.mp4")),
        Text::SourceUnreadable
    );
    h.media
        .not_found
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(message(&path), Text::SourceNoMediaTools);
}

#[test]
fn the_form_needs_a_file_and_a_link_that_is_one() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let mut form = app.new_source_video();
    let error = app.save_source_video(&form).unwrap_err();
    assert_eq!(error.field(), Some(SourceField::File));

    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    form.set_file(app.source_worker().inspect(&path).unwrap());
    assert_eq!(form.set_link("my talk"), None);
    assert!(form.link_unreadable());
    let error = app.save_source_video(&form).unwrap_err();
    assert_eq!(error.field(), Some(SourceField::Link));
    form.set_link(" ");
    assert!(!form.link_unreadable());
    app.save_source_video(&form).unwrap();
}

#[test]
fn a_youtube_link_stands_for_a_file_that_comes_later() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let mut form = app.new_source_video();
    // Another network's video cannot be watched at its link.
    form.set_link(LINK);
    assert_eq!(form.awaited_video(), None);
    let error = app.save_source_video(&form).unwrap_err();
    assert_eq!(error.message(), Text::SourceNoFile);

    form.set_link("https://youtu.be/dQw4w9WgXcQ?t=12");
    assert!(form.awaited_video().is_some());
    for (start, end, refused) in [
        ("0:10:00", "0:05:00", true),
        ("0:10:00", "0:10:30", true),
        ("0:00:00", "4:00:01", true),
        ("soon", "", true),
        ("9:00:00", "", false),
        ("0:10:00", "1:00:00", false),
        ("", "", false),
    ] {
        form.range_start = start.into();
        form.range_end = end.into();
        let saved = app.save_source_video(&form);
        assert_eq!(saved.is_err(), refused, "{start} to {end}");
        match saved {
            Ok(id) => app.remove_source_video(id).unwrap(),
            Err(error) => assert_eq!(error.field(), Some(SourceField::Range)),
        }
    }
    let id = app.save_source_video(&form).unwrap();
    let row = app.source_videos().unwrap().remove(0);
    assert!(row.awaits_file);
    assert_eq!((row.length, row.path), (Duration::ZERO, None));
    // It opens as a form with no file, and the same link.
    let mut form = app.source_video_form(id).unwrap();
    assert!(form.file().is_none());
    assert!(form.awaited_video().is_some());
    // Without the link there is nothing left to stand for the file.
    form.set_link("");
    let error = app.save_source_video(&form).unwrap_err();
    assert_eq!(error.field(), Some(SourceField::File));

    let mut form = app.source_video_form(id).unwrap();
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    form.set_file(app.source_worker().inspect(&path).unwrap());
    app.save_source_video(&form).unwrap();
    let row = app.source_videos().unwrap().remove(0);
    assert!(!row.awaits_file);
    assert_eq!(row.length, secs(HOUR));
}

#[test]
fn a_pasted_link_fills_the_credit_before_the_files_tags() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    tag(&h, &path, "Tagged title", "Tagged author");
    let worker = app.source_worker();
    let mut form = app.new_source_video();
    form.set_file(worker.inspect(&path).unwrap());
    assert_eq!(
        origin(&form, CreditField::Author),
        Some(("Tagged author", CreditOrigin::File))
    );

    // Pasted: asked once, and its answer comes before the tags.
    let link = form.set_link(&format!("{LINK}?share=copy")).unwrap();
    assert_eq!(form.set_link(LINK), None, "the same video");
    *h.credit_lookup.answer.lock().unwrap() = Some(CreditFound {
        title: None,
        ..found("Someone", "")
    });
    let answer = worker.look_up(&link).unwrap();
    assert!(form.answered(&link, &answer));
    assert_eq!(
        origin(&form, CreditField::Author),
        Some(("Someone", CreditOrigin::Link))
    );
    assert_eq!(
        origin(&form, CreditField::Title),
        Some(("Tagged title", CreditOrigin::File))
    );
    assert_eq!(
        origin(&form, CreditField::Address),
        Some((LINK, CreditOrigin::Link))
    );
    let id = app.save_source_video(&form).unwrap();
    let row = &app.source_videos().unwrap()[0];
    assert_eq!(
        (row.title.as_str(), row.author.as_str()),
        ("Tagged title", "Someone")
    );
    assert!(row.credited);

    // Opening it again shows the same form and asks nobody.
    let mut again = app.source_video_form(id).unwrap();
    assert_eq!(again.link_text(), LINK);
    assert_eq!(again.set_link(LINK), None);
    assert_eq!(again.credit(), form.credit());
    assert_eq!(*h.credit_lookup.asked.lock().unwrap(), [LINK]);
}

#[test]
fn a_link_nobody_answers_for_leaves_the_fields_to_type() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    let worker = app.source_worker();
    let mut form = app.new_source_video();
    form.set_file(worker.inspect(&path).unwrap());
    let link = form.set_link(LINK).unwrap();
    let error = worker.look_up(&link).unwrap_err();
    assert_eq!(lookup_message(&error), Text::SourceLinkUnreachable);
    form.type_credit(CreditField::Author, "Someone");
    app.save_source_video(&form).unwrap();

    // Another site's address is the credit's, and nothing is asked.
    assert_eq!(form.set_link("https://example.com/talk"), None);
    assert_eq!(
        origin(&form, CreditField::Address),
        Some(("https://example.com/talk", CreditOrigin::Link))
    );
    assert_eq!(
        origin(&form, CreditField::Author),
        Some(("Someone", CreditOrigin::Typed))
    );
    assert_eq!(h.credit_lookup.asked.lock().unwrap().len(), 1);
}

#[test]
fn an_answer_that_comes_late_fills_only_what_it_is_about() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(&path).unwrap());
    let first = form.set_link(LINK).unwrap();
    let id = app.save_source_video(&form).unwrap();

    // Saved before the answer: it goes to the saved source.
    assert!(
        app.credit_answered(id, &first, &found("Someone", "A talk"))
            .unwrap()
    );
    assert!(
        !app.credit_answered(id, &first, &found("Someone", "A talk"))
            .unwrap()
    );
    assert_eq!(app.source_videos().unwrap()[0].author, "Someone");

    // The form has another link by now: the old answer is left out.
    let second = form.set_link("https://vimeo.com/2").unwrap();
    assert!(!form.answered(&first, &found("Someone", "A talk")));
    assert_eq!(origin(&form, CreditField::Author), None);
    assert!(form.answered(&second, &found("Another", "Another talk")));
    app.save_source_video(&form).unwrap();
    assert!(
        !app.credit_answered(id, &first, &found("Someone", "A talk"))
            .unwrap()
    );
    assert_eq!(app.source_videos().unwrap()[0].author, "Another");
}

#[test]
fn a_range_is_read_as_typed_and_checked() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", 2 * HOUR);
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(&path).unwrap());
    assert_eq!(
        (form.range_start.as_str(), form.range_end.as_str()),
        ("", "")
    );

    let mut saved = |start: &str, end: &str| {
        form.range_start = start.into();
        form.range_end = end.into();
        app.save_source_video(&form)
            .map(|id| h.db.source_video(id).unwrap().unwrap().range)
            .map_err(|error| {
                assert_eq!(error.field(), Some(SourceField::Range));
                error.message()
            })
    };
    use bardo_domain::SourceVideoRepository as _;
    let range = |start, end| {
        Ok(Some(SourceRange {
            start: secs(start),
            end: secs(end),
        }))
    };
    assert_eq!(saved("1:30", "1:00:00"), range(90, HOUR));
    assert_eq!(saved("1:30", ""), range(90, 2 * HOUR));
    assert_eq!(saved("", "10:00"), range(0, 600));
    // The whole video, however it is written.
    assert_eq!(saved("0:00:00", "2:00:00"), Ok(None));
    assert_eq!(saved("", ""), Ok(None));
    assert_eq!(saved("soon", ""), Err(Text::SourceRangeTimes));
    assert_eq!(saved("10:00", "5:00"), Err(Text::SourceRangeBackwards));
    assert_eq!(saved("0:00", "2:00:02"), Err(Text::SourceRangeOutside));
    assert_eq!(saved("1:00", "1:30"), Err(Text::SourceRangeTooShort));
}

#[test]
fn a_video_longer_than_four_hours_starts_with_a_range() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "stream.mp4", "a stream", 6 * HOUR);
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(&path).unwrap());
    assert_eq!(
        (form.range_start.as_str(), form.range_end.as_str()),
        ("0:00:00", "4:00:00")
    );
    let id = app.save_source_video(&form).unwrap();
    // Saved and opened again, the form is as it was.
    let again = app.source_video_form(id).unwrap();
    assert_eq!(again.range_start, form.range_start);
    assert_eq!(again.range_end, form.range_end);
    form.range_start.clear();
    form.range_end.clear();
    assert_eq!(
        app.save_source_video(&form).unwrap_err().message(),
        Text::SourceRangeNeeded
    );
    form.range_end = "5:00:00".into();
    assert_eq!(
        app.save_source_video(&form).unwrap_err().message(),
        Text::SourceRangeTooLong
    );
}

#[test]
fn a_part_of_a_second_past_the_hour_refuses_no_range() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let mut saved = |millis: u64, range: Option<(&str, &str)>| {
        let path = files.file(&h, "talk.mp4", &format!("{millis}"), 60);
        h.media
            .reference_videos
            .lock()
            .unwrap()
            .get_mut(&path)
            .unwrap()
            .duration = Duration::from_millis(millis);
        let mut form = app.new_source_video();
        form.set_file(app.source_worker().inspect(&path).unwrap());
        if let Some((start, end)) = range {
            form.range_start = start.into();
            form.range_end = end.into();
        }
        let id = app.save_source_video(&form).unwrap();
        bardo_domain::SourceVideoRepository::source_video(&*h.db, id)
            .unwrap()
            .unwrap()
            .range
            .map(|range| (range.start.as_millis(), range.end.as_millis()))
    };
    let hour = 3_600_000;
    // As the form fills it by itself.
    assert_eq!(saved(4 * hour + 400, None), Some((0, 14_400_000)));
    assert_eq!(
        saved(5 * hour + 500, Some(("1:00:00", "5:00:00"))),
        Some((3_600_000, 18_000_000))
    );
    // To the end, where it fits.
    assert_eq!(
        saved(2 * hour + 500, Some(("1:00:00", "2:00:00"))),
        Some((3_600_000, 7_200_500))
    );
    assert_eq!(saved(2 * hour + 500, Some(("0:00", "2:00:01"))), None);
}

#[test]
fn a_moved_file_is_found_again_and_another_only_after_the_warning() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", 2 * HOUR);
    tag(&h, &path, "The talk", "Someone");
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(&path).unwrap());
    form.range_start = "1:00:00".into();
    form.type_credit(CreditField::Author, "Typed");
    let id = app.save_source_video(&form).unwrap();
    let worker = app.source_worker();
    let missing = |app: &Bardo| worker.is_missing(app.source_videos().unwrap()[0].path.as_deref());
    assert!(!missing(&app));

    let moved = files.0.path().join("renamed.mp4");
    std::fs::rename(&path, &moved).unwrap();
    files.known(&h, &moved, |_| {}, 2 * HOUR);
    assert!(missing(&app));
    // The same file, under another name and place: taken at once, with
    // the credit as it was.
    let located = app
        .locate_source_video(id, worker.inspect(&moved).unwrap(), false)
        .unwrap();
    assert!(!located.range_changed);
    assert!(!missing(&app));
    let form = app.source_video_form(id).unwrap();
    assert_eq!(form.file().unwrap().name, "renamed.mp4");
    assert_eq!(
        origin(&form, CreditField::Title),
        Some(("The talk", CreditOrigin::File))
    );

    let other = files.file(&h, "other.mp4", "another talk", 600);
    let file = worker.inspect(&other).unwrap();
    assert!(matches!(
        app.locate_source_video(id, file.clone(), false),
        Err(SourceVideoError::AnotherFile)
    ));
    assert_eq!(app.source_video_form(id).unwrap(), form);
    let located = app.locate_source_video(id, file, true).unwrap();
    assert!(located.range_changed, "it is ten minutes long");
    let form = app.source_video_form(id).unwrap();
    assert_eq!(form.range_start, "");
    assert_eq!(origin(&form, CreditField::Title), None);
    assert_eq!(
        origin(&form, CreditField::Author),
        Some(("Typed", CreditOrigin::Typed))
    );
}

#[test]
fn a_source_from_a_package_asks_for_its_file() {
    use bardo_domain::SourceVideoRepository as _;
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    let id = add(&mut app, &path);
    let mut held = h.db.source_video(id).unwrap().unwrap();
    held.file.path = None;
    h.db.save_source_video(&held).unwrap();
    let worker = app.source_worker();
    assert!(worker.is_missing(None));
    app.locate_source_video(id, worker.inspect(&path).unwrap(), false)
        .unwrap();
    assert_eq!(app.source_videos().unwrap()[0].path, Some(path));
}

#[test]
fn a_channel_is_the_projects_own() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let channel = |app: &Bardo, name: &str| {
        app.create_channel(ChannelDraft {
            name: name.into(),
            niche: "science".into(),
            language: ContentLanguage::English,
            country: Country::UnitedStates,
            ..ChannelDraft::default()
        })
        .unwrap()
        .id
    };
    let only = channel(&app, "Orbit");
    assert_eq!(app.new_source_video().channel, Some(only));
    let path = files.file(&h, "talk.mp4", "a talk", HOUR);
    let id = add(&mut app, &path);
    channel(&app, "Comets");
    assert_eq!(app.new_source_video().channel, None, "two to pick from");

    // Moved to another project, it is no longer the source's.
    let sea = project(&app, "Sea");
    h.db.move_channel(only, sea).unwrap();
    app.switch_project(space).unwrap();
    let mut form = app.source_video_form(id).unwrap();
    assert_eq!(form.channel, None);
    form.channel = Some(only);
    assert_eq!(
        app.save_source_video(&form).unwrap_err().field(),
        Some(SourceField::Channel)
    );
}

#[test]
fn a_miniature_is_a_frame_past_the_opening() {
    assert_eq!(miniature_at(secs(600)), secs(60));
    assert_eq!(miniature_at(secs(4 * HOUR)), secs(300));
}

#[test]
fn a_source_with_no_sound_is_listed_and_read_with_nothing_sent() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    project(&app, "Space");
    let path = files.file(&h, "launch.mp4", "a launch", HOUR);
    files.known(&h, &path, |info| info.audio = None, HOUR);
    let mut form = app.new_source_video();
    form.set_file(app.source_worker().inspect(&path).unwrap());
    let id = app.save_source_video(&form).unwrap();

    let rows = app.source_videos().unwrap();
    assert_eq!(rows.len(), 1);
    let plan = app.reading_status(id).unwrap().plan.unwrap();
    assert!(plan.silent && plan.sound.is_zero() && plan.missing_key.is_none());
    assert!(app.source_highlights(id).unwrap().silent);
    assert!(app.source_videos().unwrap()[0].silent, "told in the list");
}
