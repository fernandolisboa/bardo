//! The videos made from highlights (#709): what each holds of its highlight
//! and of its source. A corrected credit reaches them by a trigger of
//! `source_video`.

use bardo_domain::{
    CaptionLanguage, CreditPlaces, HighlightFrame, HighlightMaking, HighlightVideo,
    HighlightVideoRepository, NarratedPart, OnScreenCredit, ProfileId, RepositoryError,
    SoundtrackId, SourceRange, SourceVideoId, Touches, TranslationShown, VideoCredit, VideoProject,
    VideoProjectId, VideoSettings, VoiceOrder,
};
use rusqlite::{OptionalExtension, Row, named_params};
use uuid::Uuid;

use crate::highlight_making::write_making;
use crate::narrated_part::write_part;
use crate::source_video::{duration, millis};
use crate::theme::{insert_loose, insert_project_row};
use crate::{Database, boxed};

const SELECT: &str = "SELECT project_id, profile_id, highlight_id, source_id, source_file, \
     start_ms, end_ms, opening, author, title, address, own_credit, credit_in_text, \
     credit_screen, credit_card, frame, captions, touches, voice, soundtrack_id, soundtrack_file, \
     captions_in, captions_show \
     FROM highlight_video";

fn id<T: From<Uuid>>(text: &str) -> Result<T, RepositoryError> {
    Uuid::parse_str(text).map(T::from).map_err(boxed)
}

/// A row as stored, its identifiers still text.
struct VideoRow {
    project: String,
    owner: String,
    highlight: Option<String>,
    source: Option<String>,
    soundtrack: Option<String>,
    video: HighlightVideo,
}

impl VideoRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            project: row.get("project_id")?,
            owner: row.get("profile_id")?,
            highlight: row.get("highlight_id")?,
            source: row.get("source_id")?,
            soundtrack: row.get("soundtrack_id")?,
            video: HighlightVideo {
                project: VideoProjectId::from(Uuid::nil()),
                owner: ProfileId::from(Uuid::nil()),
                highlight: None,
                source: None,
                source_file: row.get("source_file")?,
                stretch: SourceRange {
                    start: duration(row.get("start_ms")?),
                    end: duration(row.get("end_ms")?),
                },
                opening: row.get("opening")?,
                // Cleaned again: a package's row gets no more trust than
                // what is typed.
                credit: VideoCredit::typed(
                    &row.get::<_, String>("author")?,
                    &row.get::<_, String>("title")?,
                    &row.get::<_, String>("address")?,
                ),
                own_credit: row.get("own_credit")?,
                places: CreditPlaces {
                    in_text: row.get("credit_in_text")?,
                    on_screen: OnScreenCredit::from_code_or_default(
                        &row.get::<_, String>("credit_screen")?,
                    ),
                    card: row.get("credit_card")?,
                },
                frame: HighlightFrame::from_code_or_default(&row.get::<_, String>("frame")?),
                captions: row.get("captions")?,
                language: CaptionLanguage {
                    shown: TranslationShown::from_code_or_default(
                        &row.get::<_, String>("captions_show")?,
                    ),
                    language: (row.get::<_, String>("captions_in")?.parse()).unwrap_or_default(),
                },
                touches: Touches::from_json(&row.get::<_, String>("touches")?),
                voice: row
                    .get::<_, Option<String>>("voice")?
                    .and_then(|voice| VoiceOrder::from_json(&voice)),
                soundtrack: None,
                soundtrack_file: row.get("soundtrack_file")?,
            },
        })
    }

    fn into_video(self) -> Result<HighlightVideo, RepositoryError> {
        Ok(HighlightVideo {
            project: id(&self.project)?,
            owner: id(&self.owner)?,
            highlight: self.highlight.as_deref().map(id).transpose()?,
            source: self.source.as_deref().map(id).transpose()?,
            soundtrack: self.soundtrack.as_deref().map(id).transpose()?,
            ..self.video
        })
    }
}

impl HighlightVideoRepository for Database {
    fn highlight_video(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightVideo>, RepositoryError> {
        self.conn()
            .query_row(
                &format!("{SELECT} WHERE project_id = ?1"),
                [project.to_string()],
                VideoRow::read,
            )
            .optional()
            .map_err(boxed)?
            .map(VideoRow::into_video)
            .transpose()
    }

    fn highlight_videos_of(
        &self,
        source: SourceVideoId,
    ) -> Result<Vec<HighlightVideo>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(&format!("{SELECT} WHERE source_id = ?1 ORDER BY start_ms"))
            .and_then(|mut statement| {
                statement
                    .query_map([source.to_string()], VideoRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(VideoRow::into_video).collect()
    }

    fn start_highlight_video(
        &self,
        project: &VideoProject,
        loose: Option<(&VideoSettings, &std::path::Path)>,
        video: &HighlightVideo,
        making: Option<&HighlightMaking>,
        parts: &[NarratedPart],
    ) -> Result<bool, RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let highlight = video.highlight.map(|id| id.to_string());
        let made = tx
            .query_row(
                "SELECT 1 FROM highlight_video WHERE highlight_id = ?1",
                [&highlight],
                |_| Ok(()),
            )
            .optional()
            .map_err(boxed)?;
        if made.is_some() {
            return Ok(false);
        }
        match loose {
            Some((settings, folder)) => insert_loose(&tx, project, settings, folder)?,
            None => insert_project_row(&tx, project)?,
        }
        tx.execute(
            "INSERT INTO highlight_video (project_id, profile_id, highlight_id, source_id,
                 source_file, start_ms, end_ms, opening, author, title, address, own_credit,
                 credit_in_text, credit_screen, credit_card, frame, captions, touches,
                 voice, soundtrack_id, soundtrack_file, captions_in, captions_show)
             VALUES (:project, :owner, :highlight, :source, :file, :start, :end, :opening,
                 :author, :title, :address, :own, :in_text, :screen, :card, :frame,
                 :captions, :touches, :voice, :soundtrack, :soundtrack_file,
                 :captions_in, :captions_show)",
            named_params! {
                ":project": video.project.to_string(),
                ":owner": video.owner.to_string(),
                ":highlight": highlight,
                ":source": video.source.map(|id| id.to_string()),
                ":file": video.source_file,
                ":start": millis(video.stretch.start),
                ":end": millis(video.stretch.end),
                ":opening": video.opening,
                ":author": video.credit.author,
                ":title": video.credit.title,
                ":address": video.credit.address,
                ":own": video.own_credit,
                ":in_text": video.places.in_text,
                ":screen": video.places.on_screen.code(),
                ":card": video.places.card,
                ":frame": video.frame.code(),
                ":captions": video.captions,
                ":touches": video.touches.to_json(),
                ":voice": video.voice.as_ref().map(VoiceOrder::to_json),
                ":soundtrack": video.soundtrack.map(|id| id.to_string()),
                ":soundtrack_file": video.soundtrack_file,
                ":captions_in": video.language.language.code(),
                ":captions_show": video.language.shown.code(),
            },
        )
        .map_err(boxed)?;
        if let Some(making) = making {
            write_making(&tx, making)?;
        }
        for part in parts {
            write_part(&tx, part)?;
        }
        tx.commit().map_err(boxed)?;
        Ok(true)
    }

    fn save_highlight_credit(&self, video: &HighlightVideo) -> Result<(), RepositoryError> {
        // One that follows its source takes what the source says now, read
        // in the same statement; with the source gone it keeps what it had.
        self.conn()
            .execute(
                "UPDATE highlight_video SET
                     author = CASE WHEN :own THEN :author ELSE COALESCE((SELECT
                         COALESCE(s.author, '') FROM source_video s
                         WHERE s.id = highlight_video.source_id), author) END,
                     title = CASE WHEN :own THEN :title ELSE COALESCE((SELECT
                         COALESCE(s.title, '') FROM source_video s
                         WHERE s.id = highlight_video.source_id), title) END,
                     address = CASE WHEN :own THEN :address ELSE COALESCE((SELECT
                         COALESCE(s.address, '') FROM source_video s
                         WHERE s.id = highlight_video.source_id), address) END,
                     own_credit = :own, credit_in_text = :in_text, credit_screen = :screen,
                     credit_card = :card
                 WHERE project_id = :project",
                named_params! {
                    ":project": video.project.to_string(),
                    ":author": video.credit.author,
                    ":title": video.credit.title,
                    ":address": video.credit.address,
                    ":own": video.own_credit,
                    ":in_text": video.places.in_text,
                    ":screen": video.places.on_screen.code(),
                    ":card": video.places.card,
                },
            )
            .map(|_| ())
            .map_err(boxed)
    }

    fn save_highlight_soundtrack(
        &self,
        project: VideoProjectId,
        soundtrack: Option<SoundtrackId>,
        file: Option<&str>,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE highlight_video SET soundtrack_id = ?2, soundtrack_file = ?3
                 WHERE project_id = ?1",
                rusqlite::params![
                    project.to_string(),
                    soundtrack.map(|id| id.to_string()),
                    file
                ],
            )
            .map(drop)
            .map_err(boxed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        CreditField, HighlightRepository, SourceCredit, SourceVideo, SourceVideoRepository,
        ThemeIdea, ThemeRepository, loose_video,
    };

    use super::*;
    use crate::source_video::tests::{Store, store};

    /// A source with a kept highlight, and a loose video made from it.
    pub(crate) struct Made {
        pub(crate) store: Store,
        pub(crate) source: SourceVideo,
        pub(crate) video: HighlightVideo,
    }

    fn start(store: &Store, video: &mut HighlightVideo) -> bool {
        let idea = ThemeIdea::new("The best part", "").unwrap();
        let settings = VideoSettings::starting(&idea, None, |_| true);
        let project = loose_video(store.owner, &idea, &settings, SystemTime::UNIX_EPOCH);
        video.project = project.id;
        store
            .db
            .start_highlight_video(
                &project,
                Some((&settings, std::path::Path::new("Loose videos"))),
                video,
                None,
                &[],
            )
            .unwrap()
    }

    pub(crate) fn made() -> Made {
        let store = store();
        let mut source = crate::source_video::tests::source(&store, None, 1);
        source.credit = SourceCredit::default();
        source.credit.type_in(CreditField::Author, "Ana");
        store.db.save_source_video(&source).unwrap();
        let highlight = crate::highlight::tests::found(source.id, 60);
        store.db.save_highlight(&highlight).unwrap();
        let mut video = HighlightVideo {
            project: VideoProjectId::new(),
            owner: store.owner,
            highlight: Some(highlight.id),
            source: Some(source.id),
            source_file: source.file.name.clone(),
            stretch: SourceRange {
                start: Duration::from_secs(60),
                end: Duration::from_millis(101_500),
            },
            opening: "Nobody expected this".into(),
            credit: VideoCredit::from(&source.credit),
            own_credit: false,
            places: CreditPlaces::default(),
            frame: HighlightFrame::Blur,
            captions: false,
            language: CaptionLanguage {
                shown: TranslationShown::Under,
                language: bardo_domain::ContentLanguage::French,
            },
            touches: Touches {
                pauses: true,
                ..Touches::default()
            },
            voice: Some(VoiceOrder {
                change: None,
                speaker: Some(1),
                dub: None,
            }),
            soundtrack: None,
            soundtrack_file: None,
        };
        assert!(start(&store, &mut video));
        Made {
            store,
            source,
            video,
        }
    }

    impl Made {
        fn stored(&self) -> HighlightVideo {
            self.store
                .db
                .highlight_video(self.video.project)
                .unwrap()
                .unwrap()
        }
    }

    #[test]
    fn a_video_made_from_a_highlight_reads_back_and_is_known_as_one() {
        let made = made();
        assert_eq!(made.stored(), made.video);
        let project = made.store.db.project(made.video.project).unwrap().unwrap();
        assert!(project.is_highlight());
        assert_eq!(
            made.store.db.highlight_videos_of(made.source.id).unwrap(),
            std::slice::from_ref(&made.video)
        );
        // One highlight, one video: a second leaves nothing behind.
        let mut second = made.video.clone();
        assert!(!start(&made.store, &mut second));
        assert_eq!(made.store.db.project(second.project).unwrap(), None);
    }

    #[test]
    fn a_corrected_credit_reaches_the_videos_that_follow_it_and_no_other() {
        let mut made = made();
        made.source.credit.type_in(CreditField::Author, "Bia Lopes");
        made.store.db.save_source_video(&made.source).unwrap();
        assert_eq!(made.stored().credit.author, "Bia Lopes");

        let own = HighlightVideo {
            credit: VideoCredit::typed("The show", "", ""),
            own_credit: true,
            ..made.stored()
        };
        made.store.db.save_highlight_credit(&own).unwrap();
        made.source.credit.type_in(CreditField::Author, "Caio");
        made.store.db.save_source_video(&made.source).unwrap();
        assert_eq!(made.stored(), own);

        // Following the source again takes what it says now.
        let follows = HighlightVideo {
            own_credit: false,
            ..own
        };
        made.store.db.save_highlight_credit(&follows).unwrap();
        assert_eq!(made.stored().credit.author, "Caio");
        // Clearing it is a correction too.
        made.source.credit.type_in(CreditField::Author, "");
        made.store.db.save_source_video(&made.source).unwrap();
        assert!(made.stored().credit.is_empty());
    }

    #[test]
    fn the_video_stays_when_its_highlight_its_source_or_its_file_goes() {
        let gone = |made: &Made| {
            let stored = made.stored();
            assert_eq!((stored.highlight, stored.source), (None, None));
            assert_eq!(stored.credit.author, "Ana");
        };
        let removed = made();
        removed
            .store
            .db
            .delete_source_video(removed.source.id)
            .unwrap();
        gone(&removed);
        // Following a source that is gone keeps what it said.
        removed
            .store
            .db
            .save_highlight_credit(&removed.stored())
            .unwrap();
        gone(&removed);

        // Another file is another video, with a credit of its own.
        let mut replaced = made();
        replaced.source.file.fingerprint = "another".into();
        replaced
            .source
            .credit
            .type_in(CreditField::Author, "Somebody else");
        let source = replaced.source.clone();
        replaced.store.db.save_source_video(&source).unwrap();
        gone(&replaced);
    }
}
