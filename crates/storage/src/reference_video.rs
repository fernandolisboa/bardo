//! Reference videos of learned styles (#384): the `reference_video`
//! table, and `provider_file`, the list of files staged at a provider
//! that Bardo has yet to see removed.

use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    Analysed, Board, BoardStill, BoardStillId, Excerpt, LearnedStyleId, ProfileId, ProjectId,
    Provider, ProviderFile, ProviderFileRepository, ReferenceVideo, ReferenceVideoId,
    ReferenceVideoRepository, RepositoryError, StagedSource, VideoAnalysis, VideoMeasures,
    YouTubeVideo,
};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT_VIDEO: &str = "SELECT id, style_id, file_name, length_ms, label, excerpt_start_ms, \
     excerpt_ms, confirmed_at, source, analysis, analysed_at, analysis_model, measured_ms, shots, \
     average_shot_ms, median_shot_ms, loudness_tenths, failure, added_at, youtube_id, failure_reason, board \
     FROM reference_video";

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn duration(millis: i64) -> Duration {
    Duration::from_millis(u64::try_from(millis).unwrap_or(0))
}

/// A reference video's row as stored.
struct VideoRow {
    id: String,
    style: String,
    file_name: String,
    length_ms: i64,
    label: String,
    excerpt_start_ms: i64,
    excerpt_ms: i64,
    confirmed_at: i64,
    source: Option<String>,
    analysis: Option<String>,
    analysed_at: Option<i64>,
    analysis_model: Option<String>,
    measured_ms: Option<i64>,
    shots: Option<i64>,
    average_shot_ms: Option<i64>,
    median_shot_ms: Option<i64>,
    loudness_tenths: Option<i64>,
    failure: Option<String>,
    added_at: i64,
    youtube_id: Option<String>,
    failure_reason: Option<String>,
    board: bool,
}

impl VideoRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            style: row.get(1)?,
            file_name: row.get(2)?,
            length_ms: row.get(3)?,
            label: row.get(4)?,
            excerpt_start_ms: row.get(5)?,
            excerpt_ms: row.get(6)?,
            confirmed_at: row.get(7)?,
            source: row.get(8)?,
            analysis: row.get(9)?,
            analysed_at: row.get(10)?,
            analysis_model: row.get(11)?,
            measured_ms: row.get(12)?,
            shots: row.get(13)?,
            average_shot_ms: row.get(14)?,
            median_shot_ms: row.get(15)?,
            loudness_tenths: row.get(16)?,
            failure: row.get(17)?,
            added_at: row.get(18)?,
            youtube_id: row.get(19)?,
            failure_reason: row.get(20)?,
            board: row.get(21)?,
        })
    }

    fn into_video(self) -> Result<ReferenceVideo, RepositoryError> {
        // An analysis that no longer reads (a row changed by hand) leaves
        // the video as not analysed rather than hiding the style.
        let analysed = match (self.analysis, self.analysed_at) {
            (Some(analysis), Some(at)) => {
                VideoAnalysis::from_json(&analysis)
                    .ok()
                    .map(|analysis| Analysed {
                        at: from_unix_millis(at),
                        model: self.analysis_model.unwrap_or_default(),
                        analysis,
                    })
            }
            _ => None,
        };
        let measures = match (
            self.measured_ms,
            self.shots,
            self.average_shot_ms,
            self.median_shot_ms,
        ) {
            (Some(measured), Some(shots), Some(average), Some(median)) => Some(VideoMeasures {
                measured: duration(measured),
                shots: u32::try_from(shots).unwrap_or(0),
                average_shot: duration(average),
                median_shot: duration(median),
                loudness_tenths: self
                    .loudness_tenths
                    .and_then(|tenths| i32::try_from(tenths).ok()),
            }),
            _ => None,
        };
        // A link is its video's id alone. An id that no longer reads (a
        // row changed by hand, another computer's package) is never sent:
        // the video reads as one with nothing to analyse, which fails when
        // learnt and can be removed, rather than hiding the style.
        let link = self.youtube_id.as_deref().and_then(YouTubeVideo::from_id);
        let unreadable_link = self.youtube_id.is_some() && link.is_none();
        let mut video = ReferenceVideo::blank();
        video.id = ReferenceVideoId::from(Uuid::parse_str(&self.id).map_err(boxed)?);
        video.style = LearnedStyleId::from(Uuid::parse_str(&self.style).map_err(boxed)?);
        video.file_name = self.file_name;
        video.length = duration(self.length_ms);
        video.excerpt = Excerpt {
            start: duration(self.excerpt_start_ms),
            length: duration(self.excerpt_ms),
        };
        // A link asks for no confirmation.
        video.confirmed_at =
            (link.is_none() && !unreadable_link).then(|| from_unix_millis(self.confirmed_at));
        video.link = link;
        video.source = self.source.map(PathBuf::from);
        video.analysed = analysed;
        video.measures = measures;
        video.failure = self.failure;
        video.failure_reason = self.failure_reason;
        video.added_at = from_unix_millis(self.added_at);
        video.board = self.board;
        Ok(video.with_label(&self.label))
    }
}

impl ReferenceVideoRepository for Database {
    fn save_reference_video(&self, video: &ReferenceVideo) -> Result<(), RepositoryError> {
        let analysed = video.analysed.as_ref();
        let measures = video.measures.as_ref();
        self.conn()
            .execute(
                "INSERT INTO reference_video (id, style_id, file_name, length_ms, label,
                     excerpt_start_ms, excerpt_ms, confirmed_at, source, analysis, analysed_at,
                     analysis_model, measured_ms, shots, average_shot_ms, median_shot_ms,
                     loudness_tenths, failure, added_at, youtube_id, failure_reason, board)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20, ?21, ?22)
                 ON CONFLICT (id) DO UPDATE SET
                     label = excluded.label,
                     source = excluded.source,
                     analysis = excluded.analysis,
                     analysed_at = excluded.analysed_at,
                     analysis_model = excluded.analysis_model,
                     measured_ms = excluded.measured_ms,
                     shots = excluded.shots,
                     average_shot_ms = excluded.average_shot_ms,
                     median_shot_ms = excluded.median_shot_ms,
                     loudness_tenths = excluded.loudness_tenths,
                     failure = excluded.failure,
                     failure_reason = excluded.failure_reason",
                params![
                    video.id.to_string(),
                    video.style.to_string(),
                    video.file_name,
                    millis(video.length),
                    video.label(),
                    millis(video.excerpt.start),
                    millis(video.excerpt.length),
                    // 0 for a link, which asks for no confirmation.
                    video.confirmed_at.map_or(0, to_unix_millis),
                    video
                        .source
                        .as_ref()
                        .map(|path| path.to_string_lossy().into_owned()),
                    analysed.map(|analysed| analysed.analysis.to_json()),
                    analysed.map(|analysed| to_unix_millis(analysed.at)),
                    analysed.map(|analysed| analysed.model.clone()),
                    measures.map(|measures| millis(measures.measured)),
                    measures.map(|measures| measures.shots),
                    measures.map(|measures| millis(measures.average_shot)),
                    measures.map(|measures| millis(measures.median_shot)),
                    measures.and_then(|measures| measures.loudness_tenths),
                    video.failure,
                    to_unix_millis(video.added_at),
                    video.link.as_ref().map(|link| link.id().to_owned()),
                    video.failure_reason,
                    video.board,
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn reference_video(
        &self,
        id: ReferenceVideoId,
    ) -> Result<Option<ReferenceVideo>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!("{SELECT_VIDEO} WHERE id = ?1"))
            .map_err(boxed)?;
        let mut rows = statement
            .query_map([id.to_string()], VideoRow::read)
            .map_err(boxed)?;
        rows.next()
            .transpose()
            .map_err(boxed)?
            .map(VideoRow::into_video)
            .transpose()
    }

    fn reference_videos(
        &self,
        style: LearnedStyleId,
    ) -> Result<Vec<ReferenceVideo>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!(
                "{SELECT_VIDEO} WHERE style_id = ?1 ORDER BY added_at, rowid"
            ))
            .map_err(boxed)?;
        let rows = statement
            .query_map([style.to_string()], VideoRow::read)
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        rows.into_iter().map(VideoRow::into_video).collect()
    }

    fn delete_reference_video(&self, id: ReferenceVideoId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM reference_video WHERE id = ?1",
                [id.to_string()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn board(&self, video: ReferenceVideoId) -> Result<Option<Board>, RepositoryError> {
        let conn = self.conn();
        let made: Option<i64> = conn
            .query_row(
                "SELECT made_at FROM reference_board WHERE video_id = ?1",
                [video.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)?;
        let Some(made) = made else {
            return Ok(None);
        };
        let mut statement = conn
            .prepare(
                "SELECT id, at_ms, file FROM board_still WHERE video_id = ?1
                 ORDER BY at_ms, rowid",
            )
            .map_err(boxed)?;
        let rows: Vec<(String, i64, String)> = statement
            .query_map([video.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(boxed)?
            .collect::<Result<_, _>>()
            .map_err(boxed)?;
        let stills = rows
            .into_iter()
            .map(|(id, at, file)| {
                Ok(BoardStill {
                    id: BoardStillId::from(Uuid::parse_str(&id).map_err(boxed)?),
                    at: duration(at),
                    file,
                })
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        Ok(Some(Board {
            made_at: from_unix_millis(made),
            stills,
        }))
    }

    fn save_board(&self, video: ReferenceVideoId, board: &Board) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "DELETE FROM reference_board WHERE video_id = ?1",
            [video.to_string()],
        )
        .map_err(boxed)?;
        tx.execute(
            "INSERT INTO reference_board (video_id, made_at) VALUES (?1, ?2)",
            params![video.to_string(), to_unix_millis(board.made_at)],
        )
        .map_err(boxed)?;
        for still in &board.stills {
            tx.execute(
                "INSERT INTO board_still (id, video_id, at_ms, file) VALUES (?1, ?2, ?3, ?4)",
                params![
                    still.id.to_string(),
                    video.to_string(),
                    millis(still.at),
                    still.file
                ],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)?;
        Ok(())
    }
}

impl ProviderFileRepository for Database {
    fn add_provider_file(&self, file: &ProviderFile) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT OR IGNORE INTO provider_file (name, profile_id, provider, mime,
                     owner_project_id, staged_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    file.staged.name,
                    file.owner.to_string(),
                    file.provider.code(),
                    file.staged.mime,
                    file.owner_project.map(|id| id.to_string()),
                    to_unix_millis(file.staged_at),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn provider_files(&self, owner: ProfileId) -> Result<Vec<ProviderFile>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT name, provider, mime, owner_project_id, staged_at FROM provider_file
                 WHERE profile_id = ?1 ORDER BY staged_at, name",
            )
            .map_err(boxed)?;
        let rows: Vec<(String, String, String, Option<String>, i64)> = statement
            .query_map([owner.to_string()], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .map_err(boxed)?
            .collect::<Result<_, _>>()
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(name, provider, mime, project, staged_at)| {
                Ok(ProviderFile {
                    staged: StagedSource { name, mime },
                    owner,
                    provider: provider.parse::<Provider>().map_err(boxed)?,
                    owner_project: project
                        .map(|id| Uuid::parse_str(&id).map(ProjectId::from))
                        .transpose()
                        .map_err(boxed)?,
                    staged_at: from_unix_millis(staged_at),
                })
            })
            .collect()
    }

    fn forget_provider_file(&self, name: &str) -> Result<(), RepositoryError> {
        self.conn()
            .execute("DELETE FROM provider_file WHERE name = ?1", [name])
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        AnalysisLimit, LearnedStyle, LearnedStyleDraft, LearnedStyleRepository, LearnedStyleText,
        ProfileRepository, ReferenceInput, ReferenceVideoDraft, StyleSection, UiLanguage,
        UserProfile,
    };

    use super::*;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn store() -> (Database, ProfileId, LearnedStyleId) {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        let style = LearnedStyle::new(
            profile.id,
            None,
            LearnedStyleText::validate(LearnedStyleDraft {
                name: "Atlas".into(),
                ..LearnedStyleDraft::default()
            })
            .unwrap(),
            at(1),
        );
        db.save_style(&style).unwrap();
        (db, profile.id, style.id)
    }

    fn video(style: LearnedStyleId, name: &str, added: u64) -> ReferenceVideo {
        ReferenceVideo::from_file(
            style,
            &ReferenceVideoDraft {
                input: ReferenceInput::File(PathBuf::from("/videos").join(name)),
                label: "Fast cuts".into(),
                start: Duration::from_secs(30),
                confirmed: true,
                board: false,
            },
            Duration::from_secs(900),
            AnalysisLimit::DEFAULT,
            at(added),
        )
        .unwrap()
    }

    fn analysis() -> VideoAnalysis {
        VideoAnalysis::read(
            r#"{"visual": "Flat shapes.", "pacing": "A cut every three seconds.",
                "script": "", "music": "", "narration": "", "themes": "",
                "subject": "How pencils are made", "names": ["Acme"],
                "moments": [{"second": 5, "shows": "The title"}],
                "music_share_percent": 80}"#,
            Excerpt {
                start: Duration::from_secs(30),
                length: Duration::from_secs(600),
            },
        )
        .unwrap()
    }

    #[test]
    fn a_reference_video_is_kept_with_its_analysis_and_measures() {
        let (db, _, style) = store();
        let mut first = video(style, "a.mp4", 10);
        db.save_reference_video(&first).unwrap();
        assert_eq!(db.reference_video(first.id).unwrap(), Some(first.clone()));

        first.measures = Some(VideoMeasures::of(
            Duration::from_secs(600),
            &[Duration::from_secs(10)],
            Some(-16.2),
        ));
        first.failure = Some("offline".into());
        db.save_reference_video(&first).unwrap();
        assert_eq!(db.reference_video(first.id).unwrap(), Some(first.clone()));

        first.take_analysis(Analysed {
            at: at(20),
            model: "gemini-test".into(),
            analysis: analysis(),
        });
        first.set_label("Hooks").unwrap();
        db.save_reference_video(&first).unwrap();
        let read = db.reference_video(first.id).unwrap().unwrap();
        assert_eq!(read, first);
        assert_eq!(read.source, None);
        assert_eq!(
            read.analysed
                .unwrap()
                .analysis
                .observation(StyleSection::Pacing),
            "A cut every three seconds."
        );
    }

    #[test]
    fn a_link_is_kept_as_its_video_id_with_no_file_and_no_confirmation() {
        let (db, _, style) = store();
        let link = YouTubeVideo::parse("https://www.youtube.com/shorts/dQw4w9WgXcQ").unwrap();
        let mut video = ReferenceVideo::from_link(
            style,
            &ReferenceVideoDraft {
                input: ReferenceInput::Link(link.clone()),
                label: String::new(),
                start: Duration::from_secs(12),
                confirmed: false,
                board: false,
            },
            AnalysisLimit::DEFAULT,
            at(10),
        )
        .unwrap();
        video.failure = Some("request_failed".into());
        video.failure_reason = Some("The video is private.".into());
        db.save_reference_video(&video).unwrap();
        let read = db.reference_video(video.id).unwrap().unwrap();
        assert_eq!(read, video);
        assert_eq!(read.link, Some(link));
        assert_eq!(read.confirmed_at, None);
        let stored: (String, i64, i64, String) = db
            .conn()
            .query_row(
                "SELECT file_name, length_ms, confirmed_at, youtube_id FROM reference_video",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(stored, (String::new(), 0, 0, "dQw4w9WgXcQ".to_owned()));

        // An id changed by hand into something else is not read as a link,
        // and the video still reads, with nothing to send.
        db.conn()
            .execute("UPDATE reference_video SET youtube_id = 'x/../y'", [])
            .unwrap();
        let read = db.reference_video(video.id).unwrap().unwrap();
        assert_eq!(
            (read.link, read.source, read.confirmed_at),
            (None, None, None)
        );
        assert_eq!(db.reference_videos(video.style).unwrap().len(), 1);
    }

    #[test]
    fn a_styles_reference_videos_come_in_the_order_added_and_go_with_it() {
        let (db, _, style) = store();
        let (second, first) = (video(style, "b.mp4", 20), video(style, "a.mp4", 10));
        db.save_reference_video(&second).unwrap();
        db.save_reference_video(&first).unwrap();
        let names = |db: &Database| -> Vec<String> {
            db.reference_videos(style)
                .unwrap()
                .into_iter()
                .map(|video| video.file_name)
                .collect()
        };
        assert_eq!(names(&db), ["a.mp4", "b.mp4"]);
        db.delete_reference_video(first.id).unwrap();
        assert_eq!(names(&db), ["b.mp4"]);
        db.delete_style(style).unwrap();
        assert!(names(&db).is_empty());
        assert_eq!(db.reference_video(second.id).unwrap(), None);
    }

    #[test]
    fn an_analysis_that_no_longer_reads_leaves_the_video_not_analysed() {
        let (db, _, style) = store();
        let mut video = video(style, "a.mp4", 10);
        video.take_analysis(Analysed {
            at: at(20),
            model: "gemini-test".into(),
            analysis: analysis(),
        });
        db.save_reference_video(&video).unwrap();
        db.conn()
            .execute("UPDATE reference_video SET analysis = 'not json'", [])
            .unwrap();
        assert!(!db.reference_video(video.id).unwrap().unwrap().is_analysed());
    }

    #[test]
    fn an_independent_copy_carries_the_reference_videos_and_a_linked_copy_none() {
        use bardo_domain::{
            CopyKind, LibraryItem, Project, ProjectColor, ProjectDetails, ProjectDraft,
            ProjectRepository, SharingRepository,
        };

        let (db, owner, _) = store();
        let project = |name: &str| {
            let project = Project::new(
                owner,
                ProjectDetails::validate(ProjectDraft {
                    name: name.into(),
                    color: ProjectColor::Amber,
                })
                .unwrap(),
                at(1),
            );
            db.save_project(&project).unwrap();
            project.id
        };
        let (space, sea) = (project("Space"), project("Sea"));
        let style = LearnedStyle::new(
            owner,
            Some(space),
            LearnedStyleText::validate(LearnedStyleDraft {
                name: "Quiet".into(),
                ..LearnedStyleDraft::default()
            })
            .unwrap(),
            at(2),
        );
        db.save_style(&style).unwrap();
        let mut analysed = video(style.id, "a.mp4", 10);
        analysed.take_analysis(Analysed {
            at: at(20),
            model: "gemini-test".into(),
            analysis: analysis(),
        });
        analysed.measures = Some(VideoMeasures::of(Duration::from_secs(600), &[], None));
        db.save_reference_video(&analysed).unwrap();
        db.save_reference_video(&video(style.id, "b.mp4", 11))
            .unwrap();
        let item = LibraryItem::Style(style.id);
        db.set_shareable(item, true).unwrap();
        let copy_of = |kind, name: &str| match db.copy_item(item, Some(sea), name, kind, at(30)) {
            Ok(LibraryItem::Style(id)) => id,
            other => panic!("not a style: {other:?}"),
        };

        let independent = db
            .reference_videos(copy_of(CopyKind::Independent, "Quiet"))
            .unwrap();
        assert_eq!(independent.len(), 2);
        assert_eq!(independent[0].file_name, "a.mp4");
        assert_ne!(independent[0].id, analysed.id);
        assert_eq!(independent[0].analysed, analysed.analysed);
        assert_eq!(independent[0].measures, analysed.measures);
        assert_eq!(independent[0].confirmed_at, analysed.confirmed_at);
        assert_eq!(independent[1].label(), "Fast cuts");

        let linked = copy_of(CopyKind::Linked, "Quiet too");
        assert!(db.reference_videos(linked).unwrap().is_empty());
        // The original keeps its own.
        assert_eq!(db.reference_videos(style.id).unwrap().len(), 2);
    }

    fn board(stills: &[u64]) -> Board {
        Board {
            made_at: at(40),
            stills: stills
                .iter()
                .map(|second| BoardStill::new(Duration::from_secs(*second)))
                .collect(),
        }
    }

    #[test]
    fn a_board_is_kept_with_its_stills_in_order_and_replaced_whole() {
        let (db, _, style) = store();
        let mut ticked = video(style, "a.mp4", 10);
        ticked.board = true;
        db.save_reference_video(&ticked).unwrap();
        assert!(db.reference_video(ticked.id).unwrap().unwrap().board);
        assert_eq!(db.board(ticked.id).unwrap(), None);

        let first = board(&[40, 35]);
        db.save_board(ticked.id, &first).unwrap();
        let kept = db.board(ticked.id).unwrap().unwrap();
        assert_eq!(kept.made_at, at(40));
        let times: Vec<u64> = kept.stills.iter().map(|still| still.at.as_secs()).collect();
        assert_eq!(times, [35, 40]);
        assert_eq!(kept.stills[1], first.stills[0]);

        db.save_board(ticked.id, &board(&[])).unwrap();
        assert_eq!(db.board(ticked.id).unwrap().unwrap().stills, []);
    }

    #[test]
    fn a_board_goes_with_its_reference_video_and_its_style() {
        let (db, _, style) = store();
        let one = video(style, "a.mp4", 10);
        let two = video(style, "b.mp4", 11);
        db.save_reference_video(&one).unwrap();
        db.save_reference_video(&two).unwrap();
        db.save_board(one.id, &board(&[31])).unwrap();
        db.save_board(two.id, &board(&[32])).unwrap();
        db.delete_reference_video(one.id).unwrap();
        assert_eq!(db.board(one.id).unwrap(), None);
        let count = |table: &str| -> i64 {
            db.conn()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        assert_eq!((count("reference_board"), count("board_still")), (1, 1));
        db.delete_style(style).unwrap();
        assert_eq!((count("reference_board"), count("board_still")), (0, 0));
    }

    #[test]
    fn no_copy_of_a_style_carries_its_boards() {
        use bardo_domain::{
            CopyKind, LibraryItem, Project, ProjectColor, ProjectDetails, ProjectDraft,
            ProjectRepository, SharingRepository,
        };

        let (db, owner, _) = store();
        let project = |name: &str| {
            let project = Project::new(
                owner,
                ProjectDetails::validate(ProjectDraft {
                    name: name.into(),
                    color: ProjectColor::Amber,
                })
                .unwrap(),
                at(1),
            );
            db.save_project(&project).unwrap();
            project.id
        };
        let (space, sea) = (project("Space"), project("Sea"));
        let style = LearnedStyle::new(
            owner,
            Some(space),
            LearnedStyleText::validate(LearnedStyleDraft {
                name: "Quiet".into(),
                ..LearnedStyleDraft::default()
            })
            .unwrap(),
            at(2),
        );
        db.save_style(&style).unwrap();
        let mut ticked = video(style.id, "a.mp4", 10);
        ticked.board = true;
        ticked.take_analysis(Analysed {
            at: at(20),
            model: "gemini-test".into(),
            analysis: analysis(),
        });
        db.save_reference_video(&ticked).unwrap();
        db.save_board(ticked.id, &board(&[35])).unwrap();
        let item = LibraryItem::Style(style.id);
        db.set_shareable(item, true).unwrap();
        let copy = match db.copy_item(item, Some(sea), "Quiet", CopyKind::Independent, at(30)) {
            Ok(LibraryItem::Style(id)) => id,
            other => panic!("not a style: {other:?}"),
        };
        let copied = db.reference_videos(copy).unwrap();
        assert_eq!(copied.len(), 1);
        // Still ticked, so the copy says it arrived without its board.
        assert!(copied[0].board);
        assert_eq!(db.board(copied[0].id).unwrap(), None);
        assert_eq!(
            bardo_domain::BoardState::of(&copied[0], None),
            bardo_domain::BoardState::LeftBehind
        );
        // Made global, the style keeps its board: it is the same style.
        db.make_global(item, "Quiet", at(50)).unwrap();
        assert_eq!(db.board(ticked.id).unwrap().unwrap().stills.len(), 1);
    }

    #[test]
    fn provider_files_are_listed_once_oldest_first_until_forgotten() {
        let (db, owner, _) = store();
        let project = ProjectId::new();
        let file = |name: &str, staged: u64, owner_project| ProviderFile {
            staged: StagedSource {
                name: name.into(),
                mime: "video/mp4".into(),
            },
            owner,
            provider: Provider::Gemini,
            owner_project,
            staged_at: at(staged),
        };
        let (late, early) = (
            file("files/late", 50, Some(project)),
            file("files/early", 40, None),
        );
        db.add_provider_file(&late).unwrap();
        db.add_provider_file(&early).unwrap();
        // Listing a file again keeps the first entry.
        db.add_provider_file(&file("files/late", 99, None)).unwrap();
        assert_eq!(db.provider_files(owner).unwrap(), [early.clone(), late]);
        assert!(db.provider_files(ProfileId::new()).unwrap().is_empty());
        db.forget_provider_file("files/late").unwrap();
        db.forget_provider_file("files/never").unwrap();
        assert_eq!(db.provider_files(owner).unwrap(), [early]);
    }
}
