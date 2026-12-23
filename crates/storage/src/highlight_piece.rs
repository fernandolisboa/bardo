//! The pieces of highlights (#708): the stretch of a source each
//! highlight's cut plays, with the words said in it.

use bardo_domain::{
    HighlightPiece, HighlightPieceId, HighlightPieceRepository, ProfileId, ReadWord,
    RepositoryError, SourceRange, VideoProjectId,
};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::timeline::{duration, nanos};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

/// A word as stored: its text, when it starts and ends, who says it.
type WordRow = (String, i64, i64, Option<u32>);

impl HighlightPieceRepository for Database {
    fn highlight_piece(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightPiece>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                "SELECT id, profile_id, picture, voice, from_ns, length_ns, start_ns, end_ns,
                        words, made_at
                 FROM highlight_piece WHERE project_id = ?1",
                [project.to_string()],
                |row| {
                    Ok((
                        (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                        (row.get(2)?, row.get(3)?),
                        (row.get(4)?, row.get(5)?),
                        (row.get(6)?, row.get(7)?),
                        row.get::<_, String>(8)?,
                        row.get(9)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some(((id, owner), (picture, voice), (from, length), (start, end), words, made_at)) =
            row
        else {
            return Ok(None);
        };
        let words: Vec<WordRow> = serde_json::from_str(&words).map_err(boxed)?;
        Ok(Some(HighlightPiece {
            id: HighlightPieceId::from(Uuid::parse_str(&id).map_err(boxed)?),
            project,
            owner: ProfileId::from(Uuid::parse_str(&owner).map_err(boxed)?),
            picture,
            voice,
            from: duration(from)?,
            length: duration(length)?,
            stretch: SourceRange {
                start: duration(start)?,
                end: duration(end)?,
            },
            words: words
                .into_iter()
                .map(|(text, start, end, speaker)| {
                    Ok(ReadWord {
                        text,
                        start: duration(start)?,
                        end: duration(end)?,
                        speaker,
                    })
                })
                .collect::<Result<_, RepositoryError>>()?,
            made_at: from_unix_millis(made_at),
        }))
    }

    fn save_highlight_piece(&self, piece: &HighlightPiece) -> Result<(), RepositoryError> {
        let words = piece
            .words
            .iter()
            .map(|word| {
                Ok((
                    word.text.as_str(),
                    nanos(word.start)?,
                    nanos(word.end)?,
                    word.speaker,
                ))
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        self.conn()
            .execute(
                "INSERT INTO highlight_piece
                     (id, project_id, profile_id, picture, voice, from_ns, length_ns, start_ns,
                      end_ns, words, made_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT (project_id) DO UPDATE SET
                     id = excluded.id, profile_id = excluded.profile_id,
                     picture = excluded.picture, voice = excluded.voice,
                     from_ns = excluded.from_ns, length_ns = excluded.length_ns,
                     start_ns = excluded.start_ns, end_ns = excluded.end_ns,
                     words = excluded.words, made_at = excluded.made_at",
                params![
                    piece.id.to_string(),
                    piece.project.to_string(),
                    piece.owner.to_string(),
                    piece.picture,
                    piece.voice,
                    nanos(piece.from)?,
                    nanos(piece.length)?,
                    nanos(piece.stretch.start)?,
                    nanos(piece.stretch.end)?,
                    serde_json::to_string(&words).map_err(boxed)?,
                    to_unix_millis(piece.made_at),
                ],
            )
            .map(|_| ())
            .map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::timeline::tests::project;

    #[test]
    fn a_piece_is_kept_to_the_nanosecond_and_a_new_one_takes_its_place() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        assert_eq!(db.highlight_piece(video.id).unwrap(), None);
        let ns = Duration::from_nanos;
        let mut piece = HighlightPiece {
            id: HighlightPieceId::new(),
            project: video.id,
            owner: video.owner,
            picture: "piece-1.mp4".into(),
            voice: "piece-1.flac".into(),
            from: ns(8_287_333_333),
            length: ns(71_712_666_667),
            stretch: SourceRange {
                start: ns(21_712_666_667),
                end: ns(51_712_666_667),
            },
            words: vec![
                ReadWord {
                    text: "Até".into(),
                    start: ns(21_800_000_001),
                    end: ns(22_000_000_001),
                    speaker: Some(2),
                },
                ReadWord {
                    text: "\"hoje\".".into(),
                    start: ns(22_100_000_001),
                    end: ns(22_400_000_001),
                    speaker: None,
                },
            ],
            made_at: SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_000),
        };
        db.save_highlight_piece(&piece).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap().as_ref(), Some(&piece));

        // The same piece with a cleaned voice, then another altogether.
        piece.voice = "piece-1-clean.flac".into();
        db.save_highlight_piece(&piece).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap().as_ref(), Some(&piece));
        piece.id = HighlightPieceId::new();
        piece.words.clear();
        db.save_highlight_piece(&piece).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap(), Some(piece));

        // It goes with its video.
        db.conn().execute("DELETE FROM video_project", []).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap(), None);
    }
}
