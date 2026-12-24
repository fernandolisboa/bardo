use super::*;
use crate::highlights::FindRequest;
use crate::scenes::tests::Harness;
use crate::source_videos::tests::{HOUR, Videos, project, secs};
use crate::testing::arriving;
use crate::{BudgetConsent, HighlightError};
use bardo_domain::{FoundIn, JobId, JobState};

const LINK: &str = "https://youtu.be/dQw4w9WgXcQ";

struct Setup {
    h: Harness,
    app: Bardo,
    files: Videos,
    id: SourceVideoId,
}

fn seen() -> FindRequest {
    FindRequest {
        found_in: FoundIn::Picture,
        ..FindRequest::default()
    }
}

/// A source with its link alone.
fn setup() -> Setup {
    let h = Harness::new();
    let mut app = h.start();
    project(&app, "Space");
    let mut form = app.new_source_video();
    form.set_link(LINK);
    let id = app.save_source_video(&form).unwrap();
    Setup {
        h,
        app,
        files: Videos::new(),
        id,
    }
}

impl Setup {
    fn start(&self) -> JobId {
        self.app
            .find_highlights(self.id, &seen(), BudgetConsent::Ask)
            .unwrap()
    }

    /// Finds moments of forty seconds that start at these seconds.
    fn found(&self, starts: &[u64]) {
        let moments: Vec<_> = starts
            .iter()
            .map(|start| {
                serde_json::json!({
                    "start_second": start, "end_second": start + 40,
                    "title": format!("At {start}"), "opening_line": "", "reason": "",
                    "kind": "action",
                })
            })
            .collect();
        self.h
            .analyst
            .answer(serde_json::json!({ "moments": moments }));
        let job = arriving::ended(&self.app, self.start());
        assert_eq!(job.state(), JobState::Done);
    }

    fn file(&self, length: u64) -> SourceFile {
        let path = self.files.file(&self.h, "match.mp4", "a match", length);
        self.app.source_worker().inspect(&path).unwrap()
    }

    fn held(&self, length: u64) -> SourceMatch {
        self.app
            .match_source_file(self.id, self.file(length), None)
            .unwrap()
            .unwrap()
    }

    fn starts(&self) -> Vec<u64> {
        let mut starts: Vec<u64> = self
            .app
            .source_highlights(self.id)
            .unwrap()
            .highlights
            .iter()
            .map(|highlight| highlight.stretch.start.as_secs())
            .collect();
        starts.sort();
        starts
    }
}

#[test]
fn a_file_that_starts_later_than_the_link_moves_every_highlight_back() {
    let mut s = setup();
    s.found(&[5, 120, 600]);
    let mut held = s.held(HOUR);
    // The first moment is what is held against the file.
    assert_eq!((held.title(), held.at_link()), ("At 5", secs(5)));
    assert_eq!(held.in_file(), secs(5));
    assert!(held.address().contains("dQw4w9WgXcQ"));
    assert_eq!(held.left_out(), (0, 3));

    // By one the file does hold: it starts a minute and a half in.
    let id = s
        .app
        .source_highlights(s.id)
        .unwrap()
        .highlights
        .iter()
        .find(|highlight| highlight.title == "At 120")
        .unwrap()
        .id;
    held = s
        .app
        .match_source_file(s.id, held.file().clone(), Some(id))
        .unwrap()
        .unwrap();
    held.starts_at("0:30").unwrap();
    assert_eq!(held.later(), 90_000);
    assert_eq!(held.plays().unwrap().start, secs(30));
    assert_eq!(held.left_out(), (1, 3));
    // Nothing changed so far.
    assert_eq!(s.starts(), [5, 120, 600]);
    assert!(s.app.source_videos().unwrap()[0].awaits_file);

    assert_eq!(s.app.take_matched_file(&held).unwrap(), 1);
    assert_eq!(s.starts(), [30, 510]);
    let row = s.app.source_videos().unwrap().remove(0);
    assert!(!row.awaits_file);
    assert_eq!(
        (row.length, row.path),
        (secs(HOUR), held.file().path.clone())
    );
    // It has its file now: it is not given one twice.
    assert!(matches!(
        s.app.take_matched_file(&held),
        Err(SourceVideoError::HasFile)
    ));
    assert_eq!(s.starts(), [30, 510]);
}

#[test]
fn a_file_that_starts_before_the_link_moves_them_on() {
    let mut s = setup();
    s.found(&[5, 600]);
    let mut held = s.held(HOUR);
    for _ in 0..3 {
        held.move_by(5_000);
    }
    held.move_by(-500);
    assert_eq!(held.in_file(), Duration::from_millis(19_500));
    assert_eq!(held.later(), -14_500);
    s.app.take_matched_file(&held).unwrap();
    assert_eq!(s.starts(), [19, 614]);
}

#[test]
fn a_moment_does_not_move_out_of_the_file() {
    let s = setup();
    s.found(&[5]);
    let mut held = s.held(300);
    held.move_by(-5_000);
    assert_eq!(held.in_file(), Duration::ZERO);
    assert!(!held.can_move(-500));
    held.move_by(-500);
    assert_eq!(held.in_file(), Duration::ZERO);
    assert_eq!(held.starts_at("5:00"), Err(Text::SourceMatchOutside));
    for typed in ["", "soon", "1:2:3:4"] {
        assert_eq!(held.starts_at(typed), Err(Text::SourceMatchTime), "{typed}");
    }
    assert_eq!(held.in_file(), Duration::ZERO);
    // It starts in the file, and ends after it.
    held.starts_at("4:59").unwrap();
    assert_eq!(held.plays(), None);
    assert_eq!(held.left_out(), (1, 1));
}

#[test]
fn with_nothing_found_the_file_is_taken_as_it_is() {
    let mut s = setup();
    let file = s.file(HOUR);
    assert_eq!(
        s.app.match_source_file(s.id, file.clone(), None).unwrap(),
        None
    );
    let mut form = s.app.source_video_form(s.id).unwrap();
    assert!(form.file().is_none());
    form.set_file(file.clone());
    s.app.save_source_video(&form).unwrap();
    assert_eq!(s.app.source_video_form(s.id).unwrap().file(), Some(&file));
    assert!(matches!(
        s.app.match_source_file(s.id, file, None),
        Err(SourceVideoError::HasFile)
    ));
}

#[test]
fn the_file_waits_while_the_link_is_watched() {
    let mut s = setup();
    s.found(&[5]);
    let held = s.held(HOUR);
    s.h.analyst
        .held
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let job = s.start();
    arriving::wait_until("the request is out", || s.h.analyst.requests().len() == 2);
    assert!(matches!(
        s.app.take_matched_file(&held),
        Err(SourceVideoError::BeingSearched)
    ));
    // One chosen now is told at once.
    assert!(matches!(
        s.app.match_source_file(s.id, s.file(HOUR), None),
        Err(SourceVideoError::BeingSearched)
    ));
    s.app.cancel_job(job).unwrap();
    s.h.analyst
        .held
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let job = arriving::ended(&s.app, job);
    s.app.take_matched_file(&held).unwrap();
    // The search was of the link: it does not go on over the file.
    let state = s.app.source_highlights(s.id).unwrap().finding;
    assert_eq!(state, crate::FindingState::Idle);
    arriving::retried(&s.app, job.id());
    assert_eq!(s.starts(), [5]);
    assert_eq!(s.h.analyst.requests().len(), 2);
}

#[test]
fn a_video_of_a_highlight_is_made_once_the_file_is_there() {
    let mut s = setup();
    crate::ad_angles::testing::channel(&s.app);
    let mut form = s.app.source_video_form(s.id).unwrap();
    form.channel = s.app.source_channels().unwrap().first().map(|held| held.0);
    s.app.save_source_video(&form).unwrap();
    s.found(&[60]);
    let id = s.app.source_highlights(s.id).unwrap().highlights[0].id;
    s.app.decide_highlight(id, HighlightState::Kept).unwrap();
    assert!(matches!(
        s.app.making_plan(id),
        Err(HighlightError::NoFileYet)
    ));
    let held = s.held(HOUR);
    s.app.take_matched_file(&held).unwrap();
    s.app.make_highlight(id, false, BudgetConsent::Ask).unwrap();
    assert!(
        s.app
            .source_highlights(s.id)
            .unwrap()
            .video_of(id)
            .is_some()
    );
}

#[test]
fn a_link_to_another_video_asks_before_the_highlights_leave() {
    let mut s = setup();
    let mut form = s.app.source_video_form(s.id).unwrap();
    // With nothing found there is nothing to ask.
    form.set_link("https://youtu.be/aaaaaaaaaaa");
    s.app.save_source_video(&form).unwrap();
    s.found(&[5]);
    // The same video under another address is the same.
    let mut form = s.app.source_video_form(s.id).unwrap();
    form.set_link("https://www.youtube.com/watch?v=aaaaaaaaaaa");
    s.app.save_source_video(&form).unwrap();
    assert_eq!(s.starts(), [5]);
    form.set_link(LINK);
    assert!(matches!(
        s.app.save_source_video(&form),
        Err(SourceVideoError::AnotherVideo {
            highlights: 1,
            kept: 0
        })
    ));
    assert_eq!(s.starts(), [5]);
    form.accept_another_video();
    s.app.save_source_video(&form).unwrap();
    assert!(s.starts().is_empty());
}

#[test]
fn a_highlight_the_file_holds_in_part_is_told() {
    let s = setup();
    s.found(&[5, 120]);
    let mut held = s.held(HOUR);
    assert_eq!(held.cut_short(), 0);
    // The first one started ten seconds before the file does.
    held.later = 15_000;
    assert_eq!((held.cut_short(), held.left_out()), (1, (0, 2)));
}
