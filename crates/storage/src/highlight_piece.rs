//! The pieces of highlights (#708): the stretch of a source each
//! highlight's cut plays, with the words said in it, and where the faces in
//! it are (#710).

use std::time::Duration;

use bardo_domain::{
    FacePoint, FollowedFace, FollowedShot, HighlightPiece, HighlightPieceId,
    HighlightPieceRepository, PictureSize, PieceFaces, PieceVoice, PieceVoiceId, ProfileId,
    ReadWord, Region, RepositoryError, SourceRange, VideoProjectId, VoiceOrder,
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
                        words, made_at, strongest_start_ns, strongest_end_ns, sounds,
                        strong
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
                        (row.get(10)?, row.get(11)?),
                        (row.get::<_, String>(12)?, row.get::<_, String>(13)?),
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((
            (id, owner),
            (picture, voice),
            (from, length),
            (start, end),
            words,
            made_at,
            (strongest_start, strongest_end),
            (sounds, strong),
        )) = row
        else {
            return Ok(None);
        };
        let words: Vec<WordRow> = serde_json::from_str(&words).map_err(boxed)?;
        let range = |start, end| {
            Ok::<_, RepositoryError>(SourceRange {
                start: duration(start)?,
                end: duration(end)?,
            })
        };
        let ranges = |column: &str| {
            serde_json::from_str::<Vec<(i64, i64)>>(column)
                .map_err(boxed)?
                .into_iter()
                .map(|(start, end)| range(start, end))
                .collect::<Result<Vec<_>, _>>()
        };
        let mut piece = HighlightPiece {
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
            strongest: match (strongest_start, strongest_end) {
                (Some(start), Some(end)) => Some(range(start, end)?),
                _ => None,
            },
            strong: ranges(&strong)?,
            sounds: ranges(&sounds)?,
            made_at: from_unix_millis(made_at),
            dub: None,
        };
        if piece.voice != piece.first_voice() {
            piece.dub = (self.piece_voices(piece.id)?.iter())
                .find(|voice| voice.file == piece.voice)
                .and_then(PieceVoice::dub);
        }
        Ok(Some(piece))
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
        let ranges = |ranges: &[SourceRange]| {
            let rows = ranges
                .iter()
                .map(|range| Ok((nanos(range.start)?, nanos(range.end)?)))
                .collect::<Result<Vec<_>, RepositoryError>>()?;
            serde_json::to_string(&rows).map_err(boxed)
        };
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        // What was seen in the piece it takes the place of is not in it,
        // and the voices made for that one say something else.
        for of_piece in ["piece_faces", "piece_voice"] {
            tx.execute(
                &format!(
                    "DELETE FROM {of_piece} WHERE piece_id IN
                         (SELECT id FROM highlight_piece WHERE project_id = ?1 AND id <> ?2)"
                ),
                params![piece.project.to_string(), piece.id.to_string()],
            )
            .map_err(boxed)?;
        }
        tx.execute(
            "INSERT INTO highlight_piece
                     (id, project_id, profile_id, picture, voice, from_ns, length_ns, start_ns,
                      end_ns, words, made_at, strongest_start_ns, strongest_end_ns, sounds,
                      strong)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT (project_id) DO UPDATE SET
                     id = excluded.id, profile_id = excluded.profile_id,
                     picture = excluded.picture, voice = excluded.voice,
                     from_ns = excluded.from_ns, length_ns = excluded.length_ns,
                     start_ns = excluded.start_ns, end_ns = excluded.end_ns,
                     words = excluded.words, made_at = excluded.made_at,
                     strongest_start_ns = excluded.strongest_start_ns,
                     strongest_end_ns = excluded.strongest_end_ns,
                     sounds = excluded.sounds, strong = excluded.strong",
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
                piece.strongest.map(|said| nanos(said.start)).transpose()?,
                piece.strongest.map(|said| nanos(said.end)).transpose()?,
                ranges(&piece.sounds)?,
                ranges(&piece.strong)?,
            ],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)
    }

    fn piece_faces(&self, piece: HighlightPieceId) -> Result<Option<PieceFaces>, RepositoryError> {
        let row: Option<(u32, u32, bool, String, String)> = self
            .conn()
            .query_row(
                "SELECT width, height, looked, shots, cameras FROM piece_faces
                 WHERE piece_id = ?1",
                [piece.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((width, height, looked, shots, cameras)) = row else {
            return Ok(None);
        };
        let place = |value: i32| value as f32 / PLACES;
        let cameras: Vec<Option<CameraRow>> = serde_json::from_str(&cameras).map_err(boxed)?;
        let camera = |shot: usize| {
            let (x, y, width, height) = cameras.get(shot).copied().flatten()?;
            Some(Region {
                x: place(x),
                y: place(y),
                width: place(width),
                height: place(height),
            })
        };
        let face = |points: Vec<PointRow>| FollowedFace {
            points: points
                .into_iter()
                .map(|(at, x, y, width, height)| FacePoint {
                    at: Duration::from_millis(at),
                    region: Region {
                        x: place(x),
                        y: place(y),
                        width: place(width),
                        height: place(height),
                    },
                })
                .collect(),
        };
        let shots = serde_json::from_str::<Vec<ShotRow>>(&shots)
            .map_err(boxed)?
            .into_iter()
            .enumerate()
            .map(|(number, (start, end, speaking, faces))| {
                Ok(FollowedShot {
                    range: SourceRange {
                        start: duration(start)?,
                        end: duration(end)?,
                    },
                    speaking: speaking.filter(|face| *face < faces.len()),
                    faces: faces.into_iter().map(face).collect(),
                    camera: camera(number),
                })
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        Ok(Some(PieceFaces {
            piece,
            picture: PictureSize::new(width, height),
            looked,
            shots,
        }))
    }

    fn save_piece_faces(&self, faces: &PieceFaces) -> Result<(), RepositoryError> {
        let place = |value: f32| (value * PLACES).round() as i32;
        let shots = faces
            .shots
            .iter()
            .map(|shot| {
                let points = |face: &FollowedFace| {
                    face.points
                        .iter()
                        .map(|point| {
                            let region = point.region;
                            (
                                point.at.as_millis() as u64,
                                place(region.x),
                                place(region.y),
                                place(region.width),
                                place(region.height),
                            )
                        })
                        .collect()
                };
                Ok((
                    nanos(shot.range.start)?,
                    nanos(shot.range.end)?,
                    shot.speaking,
                    shot.faces.iter().map(points).collect(),
                ))
            })
            .collect::<Result<Vec<ShotRow>, RepositoryError>>()?;
        let cameras: Vec<Option<CameraRow>> = (faces.shots.iter())
            .map(|shot| {
                (shot.camera)
                    .map(|at| (place(at.x), place(at.y), place(at.width), place(at.height)))
            })
            .collect();
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO piece_faces
                     (piece_id, width, height, looked, shots, cameras)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    faces.piece.to_string(),
                    faces.picture.width,
                    faces.picture.height,
                    faces.looked,
                    serde_json::to_string(&shots).map_err(boxed)?,
                    serde_json::to_string(&cameras).map_err(boxed)?,
                ],
            )
            .map(|_| ())
            .map_err(boxed)
    }

    fn piece_voices(&self, piece: HighlightPieceId) -> Result<Vec<PieceVoice>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(
                "SELECT voice.id, piece.project_id, voice.asked, voice.file, voice.model,
                        voice.covered, voice.made_at, voice.said
                 FROM piece_voice AS voice
                 JOIN highlight_piece AS piece ON piece.id = voice.piece_id
                 WHERE voice.piece_id = ?1 ORDER BY voice.made_at, voice.rowid",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([piece.to_string()], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            (row.get(3)?, row.get(4)?),
                            row.get::<_, String>(5)?,
                            (row.get(6)?, row.get::<_, String>(7)?),
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        let mut voices = Vec::with_capacity(rows.len());
        for (id, project, asked, (file, model), covered, (made_at, said)) in rows {
            // One a newer Bardo asked for in words of its own is left aside.
            let Some(order) = VoiceOrder::from_json(&asked) else {
                continue;
            };
            voices.push(PieceVoice {
                id: Uuid::parse_str(&id).map_err(boxed)?.into(),
                piece,
                project: Uuid::parse_str(&project).map_err(boxed)?.into(),
                order,
                file,
                model,
                covered: serde_json::from_str::<Vec<(i64, i64)>>(&covered)
                    .map_err(boxed)?
                    .into_iter()
                    .map(|(start, end)| {
                        Ok(SourceRange {
                            start: duration(start)?,
                            end: duration(end)?,
                        })
                    })
                    .collect::<Result<_, RepositoryError>>()?,
                said: serde_json::from_str::<Vec<(String, i64, i64)>>(&said)
                    .map_err(boxed)?
                    .into_iter()
                    .map(|(text, start, end)| {
                        Ok(ReadWord {
                            text,
                            start: duration(start)?,
                            end: duration(end)?,
                            speaker: None,
                        })
                    })
                    .collect::<Result<_, RepositoryError>>()?,
                made_at: from_unix_millis(made_at),
            });
        }
        Ok(voices)
    }

    fn add_piece_voice(
        &self,
        voice: &PieceVoice,
        replaced: Option<PieceVoiceId>,
    ) -> Result<bool, RepositoryError> {
        let covered = voice
            .covered
            .iter()
            .map(|range| Ok((nanos(range.start)?, nanos(range.end)?)))
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        let said = (voice.said.iter())
            .map(|word| Ok((word.text.as_str(), nanos(word.start)?, nanos(word.end)?)))
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let plays = tx
            .execute(
                "UPDATE highlight_piece SET voice = ?2 WHERE id = ?1",
                params![voice.piece.to_string(), voice.file],
            )
            .map_err(boxed)?;
        if plays == 0 {
            return Ok(false);
        }
        if let Some(replaced) = replaced {
            tx.execute(
                "DELETE FROM piece_voice WHERE id = ?1",
                [replaced.to_string()],
            )
            .map_err(boxed)?;
        }
        tx.execute(
            "INSERT INTO piece_voice (id, piece_id, asked, file, model, covered, made_at, said)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                voice.id.to_string(),
                voice.piece.to_string(),
                voice.order.to_json(),
                voice.file,
                voice.model,
                serde_json::to_string(&covered).map_err(boxed)?,
                to_unix_millis(voice.made_at),
                serde_json::to_string(&said).map_err(boxed)?,
            ],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)?;
        Ok(true)
    }

    fn use_piece_voice(&self, piece: HighlightPieceId, file: &str) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE highlight_piece SET voice = ?2 WHERE id = ?1",
                params![piece.to_string(), file],
            )
            .map(drop)
            .map_err(boxed)
    }
}

/// A place of a face as stored: when, and its middle and size in
/// [`PLACES`]ths of the picture.
type PointRow = (u64, i32, i32, i32, i32);

/// A shot as stored: its start and end, who speaks, and each face's places.
type ShotRow = (i64, i64, Option<usize>, Vec<Vec<PointRow>>);

/// The camera over a shot as stored: its middle and size.
type CameraRow = (i32, i32, i32, i32);

/// The parts of a picture's side a face's place is kept in: finer than a
/// pixel of any picture that is looked at.
const PLACES: f32 = 10_000.0;

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::timeline::tests::project;

    fn faces(piece: HighlightPieceId) -> PieceFaces {
        let ns = Duration::from_nanos;
        let shot = |start, end, speaking, faces: &[f32]| FollowedShot {
            range: SourceRange { start, end },
            faces: faces
                .iter()
                .map(|x| FollowedFace {
                    points: [0, 250]
                        .map(|at| FacePoint {
                            at: Duration::from_millis(at),
                            region: Region {
                                x: *x,
                                // Partly out of the picture.
                                y: -0.0123,
                                width: 0.1016,
                                height: 0.25,
                            },
                        })
                        .to_vec(),
                })
                .collect(),
            speaking,
            camera: speaking.map(|_| Region {
                x: 0.8611,
                y: 0.8402,
                width: 0.24,
                height: 0.2601,
            }),
        };
        PieceFaces {
            piece,
            picture: PictureSize::new(1920, 1080),
            looked: true,
            shots: vec![
                shot(ns(0), ns(4_033_333_333), Some(1), &[0.25, 0.7501]),
                shot(ns(4_033_333_333), ns(71_712_666_667), None, &[]),
            ],
        }
    }

    #[test]
    fn a_piece_plays_the_voice_made_last_and_goes_back_to_the_first() {
        use bardo_domain::{
            ContentLanguage, DubOrder, GenerationPresets, NewVoice, Provider, VoiceRef,
        };

        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        let ms = Duration::from_millis;
        let mut piece = HighlightPiece {
            id: HighlightPieceId::new(),
            project: video.id,
            owner: video.owner,
            picture: "piece-1.mp4".into(),
            voice: "piece-1.flac".into(),
            from: ms(0),
            length: ms(70_000),
            stretch: SourceRange {
                start: ms(20_000),
                end: ms(50_000),
            },
            words: Vec::new(),
            strongest: None,
            strong: Vec::new(),
            sounds: Vec::new(),
            made_at: SystemTime::UNIX_EPOCH,
            dub: None,
        };
        db.save_highlight_piece(&piece).unwrap();
        let voice = |change: Option<NewVoice>, end: u64, at: u64| {
            let id = PieceVoiceId::new();
            PieceVoice {
                id,
                piece: piece.id,
                project: video.id,
                order: VoiceOrder {
                    speaker: change.as_ref().map(|_| 1),
                    change,
                    dub: None,
                },
                file: piece.voice_file(id),
                model: "model".into(),
                covered: vec![SourceRange {
                    start: ms(19_500),
                    end: ms(end),
                }],
                said: Vec::new(),
                made_at: SystemTime::UNIX_EPOCH + ms(at),
            }
        };
        let clean = voice(None, 50_500, 1);
        let changed = voice(
            Some(NewVoice {
                narrator: "Ana".into(),
                voice: VoiceRef::new(Provider::ElevenLabs, "abc", "Rachel").unwrap(),
                presets: GenerationPresets::default(),
            }),
            50_500,
            2,
        );
        let plays = || db.highlight_piece(video.id).unwrap().unwrap().voice;
        assert!(db.add_piece_voice(&clean, None).unwrap());
        assert!(db.add_piece_voice(&changed, None).unwrap());
        assert_eq!(plays(), changed.file);
        assert_eq!(
            db.piece_voices(piece.id).unwrap(),
            [clean.clone(), changed.clone()]
        );
        db.use_piece_voice(piece.id, &piece.voice).unwrap();
        assert_eq!(plays(), "piece-1.flac");

        // One carried further takes the place of what it carries.
        let further = voice(None, 60_000, 3);
        assert!(db.add_piece_voice(&further, Some(clean.id)).unwrap());
        assert_eq!(db.piece_voices(piece.id).unwrap(), [changed, further]);

        // A dub is read with the piece while it plays it (#718).
        let mut dub = voice(None, 60_000, 4);
        dub.order.dub = Some(DubOrder {
            language: ContentLanguage::Portuguese,
            masked: vec!["damn".into()],
        });
        dub.said = vec![ReadWord {
            text: "Até".into(),
            start: ms(20_000),
            end: ms(20_400),
            speaker: None,
        }];
        db.add_piece_voice(&dub, None).unwrap();
        let read = || db.highlight_piece(video.id).unwrap().unwrap().dub;
        assert_eq!(read(), dub.dub());
        assert_eq!(db.piece_voices(piece.id).unwrap().last(), Some(&dub));
        db.use_piece_voice(piece.id, &piece.voice).unwrap();
        assert_eq!(read(), None);

        // Cut anew, it has none, and a voice made meanwhile is not kept.
        let before = piece.id;
        piece.id = HighlightPieceId::new();
        db.save_highlight_piece(&piece).unwrap();
        assert!(db.piece_voices(before).unwrap().is_empty());
        assert!(!db.add_piece_voice(&clean, None).unwrap());
        assert_eq!(plays(), "piece-1.flac");
    }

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
            strongest: Some(SourceRange {
                start: ns(20_000_000_001),
                end: ns(24_000_000_000),
            }),
            strong: vec![SourceRange {
                start: ns(40_000_000_003),
                end: ns(41_000_000_000),
            }],
            sounds: vec![SourceRange {
                start: ns(30_000_000_000),
                end: ns(31_500_000_000),
            }],
            made_at: SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_000),
            dub: None,
        };
        db.save_highlight_piece(&piece).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap().as_ref(), Some(&piece));

        // The same piece with a cleaned voice, then another altogether.
        piece.voice = "piece-1-clean.flac".into();
        // The faces found in it stay through the first, not the second.
        assert_eq!(db.piece_faces(piece.id).unwrap(), None);
        let mut faces = faces(piece.id);
        db.save_piece_faces(&faces).unwrap();
        db.save_highlight_piece(&piece).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap().as_ref(), Some(&piece));
        assert_eq!(db.piece_faces(piece.id).unwrap().as_ref(), Some(&faces));
        let before = piece.id;
        piece.id = HighlightPieceId::new();
        piece.words.clear();
        db.save_highlight_piece(&piece).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap(), Some(piece));
        assert_eq!(db.piece_faces(before).unwrap(), None);

        // Looked at again, the last look counts; all of it goes with its
        // video.
        let id = db.highlight_piece(video.id).unwrap().unwrap().id;
        faces.piece = id;
        db.save_piece_faces(&faces).unwrap();
        faces.shots.truncate(1);
        db.save_piece_faces(&faces).unwrap();
        assert_eq!(db.piece_faces(id).unwrap().as_ref(), Some(&faces));
        db.conn().execute("DELETE FROM video_project", []).unwrap();
        assert_eq!(db.highlight_piece(video.id).unwrap(), None);
        assert_eq!(db.piece_faces(id).unwrap(), None);
        assert!(db.save_piece_faces(&faces).is_err(), "a piece that is gone");
    }
}
