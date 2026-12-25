//! Readings (#706): the `reading` table and its parts, shots and speakers,
//! by profile and file fingerprint.

use std::collections::HashMap;
use std::time::SystemTime;

use bardo_domain::{
    HeardSound, ProfileId, Provider, ReadStretches, ReadWord, Reading, ReadingPart,
    ReadingRepository, ReadingShots, RepositoryError, SourceRange, Speaker, TranscriptionExtras,
};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::source_video::{duration, millis};
use crate::{Database, boxed, to_unix_millis};

/// A word as its part's JSON holds it.
type WordRow = (String, i64, i64, Option<u32>);
type SoundRow = (String, i64, i64);

fn stretch(start: i64, end: i64) -> SourceRange {
    SourceRange {
        start: duration(start),
        end: duration(end),
    }
}

/// The reading of the file, made when `owner` still uses the file and has
/// none.
fn reading_id(
    conn: &Connection,
    owner: &str,
    fingerprint: &str,
) -> rusqlite::Result<Option<String>> {
    conn.execute(
        "INSERT INTO reading (id, profile_id, fingerprint, created_at)
         SELECT ?1, ?2, ?3, ?4
         WHERE EXISTS (SELECT 1 FROM source_video WHERE profile_id = ?2 AND fingerprint = ?3)
            OR EXISTS (SELECT 1 FROM footage_file WHERE profile_id = ?2 AND fingerprint = ?3)
         ON CONFLICT (profile_id, fingerprint) DO NOTHING",
        params![
            Uuid::new_v4().to_string(),
            owner,
            fingerprint,
            to_unix_millis(SystemTime::now())
        ],
    )?;
    held(conn, owner, fingerprint)
}

fn held(conn: &Connection, owner: &str, fingerprint: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT id FROM reading WHERE profile_id = ?1 AND fingerprint = ?2",
        [owner, fingerprint],
        |row| row.get(0),
    )
    .optional()
}

fn parts(conn: &Connection, id: &str) -> Result<Vec<ReadingPart>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT start_ms, end_ms, provider, model, tells_speakers, tells_sounds, words, sounds
             FROM reading_part WHERE reading_id = ?1 ORDER BY start_ms",
        )
        .map_err(boxed)?;
    let mut rows = statement.query([id]).map_err(boxed)?;
    let mut parts = Vec::new();
    while let Some(row) = rows.next().map_err(boxed)? {
        let words: String = row.get(6).map_err(boxed)?;
        let sounds: String = row.get(7).map_err(boxed)?;
        let words: Vec<WordRow> = serde_json::from_str(&words).map_err(boxed)?;
        let sounds: Vec<SoundRow> = serde_json::from_str(&sounds).map_err(boxed)?;
        parts.push(ReadingPart {
            range: stretch(row.get(0).map_err(boxed)?, row.get(1).map_err(boxed)?),
            provider: row
                .get::<_, String>(2)
                .map_err(boxed)?
                .parse::<Provider>()
                .map_err(boxed)?,
            model: row.get(3).map_err(boxed)?,
            told: TranscriptionExtras {
                speakers: row.get(4).map_err(boxed)?,
                sounds: row.get(5).map_err(boxed)?,
            },
            words: words
                .into_iter()
                .map(|(text, start, end, speaker)| ReadWord {
                    text,
                    start: duration(start),
                    end: duration(end),
                    speaker,
                })
                .collect(),
            sounds: sounds
                .into_iter()
                .map(|(text, start, end)| HeardSound {
                    text,
                    start: duration(start),
                    end: duration(end),
                })
                .collect(),
        });
    }
    Ok(parts)
}

fn shots(conn: &Connection, id: &str) -> Result<Vec<ReadingShots>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT start_ms, end_ms, changes FROM reading_shots WHERE reading_id = ?1
             ORDER BY start_ms",
        )
        .map_err(boxed)?;
    let mut rows = statement.query([id]).map_err(boxed)?;
    let mut shots = Vec::new();
    while let Some(row) = rows.next().map_err(boxed)? {
        let changes: String = row.get(2).map_err(boxed)?;
        let changes: Vec<i64> = serde_json::from_str(&changes).map_err(boxed)?;
        shots.push(ReadingShots {
            range: stretch(row.get(0).map_err(boxed)?, row.get(1).map_err(boxed)?),
            changes: changes.into_iter().map(duration).collect(),
        });
    }
    Ok(shots)
}

impl ReadingRepository for Database {
    fn reading(
        &self,
        owner: ProfileId,
        fingerprint: &str,
    ) -> Result<Option<Reading>, RepositoryError> {
        let conn = self.conn();
        let Some(id) = held(&conn, &owner.to_string(), fingerprint).map_err(boxed)? else {
            return Ok(None);
        };
        let speakers = conn
            .prepare(
                "SELECT number, name, same_as FROM reading_speaker WHERE reading_id = ?1
                 ORDER BY number",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([&id], |row| {
                        Ok(Speaker {
                            number: row.get(0)?,
                            name: row.get(1)?,
                            same_as: row.get(2)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        Ok(Some(Reading {
            parts: parts(&conn, &id)?,
            shots: shots(&conn, &id)?,
            speakers,
        }))
    }

    fn read_stretches(
        &self,
        owner: ProfileId,
    ) -> Result<HashMap<String, ReadStretches>, RepositoryError> {
        let conn = self.conn();
        let mut all: HashMap<String, ReadStretches> = HashMap::new();
        for (table, words) in [("reading_part", true), ("reading_shots", false)] {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT r.fingerprint, p.start_ms, p.end_ms FROM {table} p
                     JOIN reading r ON r.id = p.reading_id
                     WHERE r.profile_id = ?1 ORDER BY p.start_ms"
                ))
                .map_err(boxed)?;
            let rows = statement
                .query_map([owner.to_string()], |row| {
                    Ok((row.get::<_, String>(0)?, stretch(row.get(1)?, row.get(2)?)))
                })
                .map_err(boxed)?;
            for row in rows {
                let (fingerprint, range) = row.map_err(boxed)?;
                let held = all.entry(fingerprint).or_default();
                if words {
                    held.words.push(range);
                } else {
                    held.shots.push(range);
                }
            }
        }
        Ok(all)
    }

    fn save_reading_part(
        &self,
        owner: ProfileId,
        fingerprint: &str,
        part: &ReadingPart,
    ) -> Result<bool, RepositoryError> {
        let words: Vec<WordRow> = part
            .words
            .iter()
            .map(|word| {
                (
                    word.text.clone(),
                    millis(word.start),
                    millis(word.end),
                    word.speaker,
                )
            })
            .collect();
        let sounds: Vec<SoundRow> = part
            .sounds
            .iter()
            .map(|sound| (sound.text.clone(), millis(sound.start), millis(sound.end)))
            .collect();
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(boxed)?;
        let Some(id) = reading_id(&transaction, &owner.to_string(), fingerprint).map_err(boxed)?
        else {
            return Ok(false);
        };
        transaction
            .execute(
                "INSERT INTO reading_part (reading_id, start_ms, end_ms, provider, model,
                     tells_speakers, tells_sounds, words, sounds)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id,
                    millis(part.range.start),
                    millis(part.range.end),
                    part.provider.code(),
                    part.model,
                    part.told.speakers,
                    part.told.sounds,
                    serde_json::to_string(&words).map_err(boxed)?,
                    serde_json::to_string(&sounds).map_err(boxed)?,
                ],
            )
            .map_err(boxed)?;
        for number in part.speakers() {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO reading_speaker (reading_id, number) VALUES (?1, ?2)",
                    params![id, number],
                )
                .map_err(boxed)?;
        }
        transaction.commit().map_err(boxed)?;
        Ok(true)
    }

    fn save_reading_shots(
        &self,
        owner: ProfileId,
        fingerprint: &str,
        shots: &ReadingShots,
    ) -> Result<bool, RepositoryError> {
        let changes: Vec<i64> = shots.changes.iter().copied().map(millis).collect();
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(boxed)?;
        let Some(id) = reading_id(&transaction, &owner.to_string(), fingerprint).map_err(boxed)?
        else {
            return Ok(false);
        };
        transaction
            .execute(
                "INSERT INTO reading_shots (reading_id, start_ms, end_ms, changes)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (reading_id, start_ms) DO UPDATE SET
                     end_ms = excluded.end_ms, changes = excluded.changes",
                params![
                    id,
                    millis(shots.range.start),
                    millis(shots.range.end),
                    serde_json::to_string(&changes).map_err(boxed)?,
                ],
            )
            .map_err(boxed)?;
        transaction.commit().map_err(boxed)?;
        Ok(true)
    }

    fn save_speakers(
        &self,
        owner: ProfileId,
        fingerprint: &str,
        speakers: &[Speaker],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(boxed)?;
        let Some(id) = held(&transaction, &owner.to_string(), fingerprint).map_err(boxed)? else {
            return Ok(());
        };
        for speaker in speakers {
            transaction
                .execute(
                    "INSERT INTO reading_speaker (reading_id, number, name, same_as)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (reading_id, number) DO UPDATE SET
                         name = excluded.name, same_as = excluded.same_as",
                    params![id, speaker.number, speaker.name, speaker.same_as],
                )
                .map_err(boxed)?;
        }
        transaction.commit().map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use std::time::SystemTime;

    use bardo_domain::{
        AssetSource, Channel, ChannelDetails, ChannelDraft, ChannelRepository, FootageFile,
        FootageRepository, MediaAsset, MediaAssetId, MediaAssetRepository, MediaKind, Niche,
        PictureSize, RemovalRepository, SourceVideoId, SourceVideoRepository, Theme, ThemeIdea,
        ThemeRepository, VideoProject,
    };

    use super::*;
    use crate::source_video::tests::{Store, source, store};

    fn seconds(start: u64, end: u64) -> SourceRange {
        SourceRange {
            start: Duration::from_secs(start),
            end: Duration::from_secs(end),
        }
    }

    fn part(start: u64, end: u64, speaker: Option<u32>) -> ReadingPart {
        let at = Duration::from_secs(start);
        ReadingPart {
            range: seconds(start, end),
            provider: Provider::ElevenLabs,
            model: "scribe".into(),
            told: TranscriptionExtras {
                speakers: true,
                sounds: false,
            },
            words: vec![ReadWord {
                text: "\"Olá\", disse".into(),
                start: at + Duration::from_millis(125),
                end: at + Duration::from_millis(900),
                speaker,
            }],
            sounds: vec![HeardSound {
                text: "laughter".into(),
                start: at + Duration::from_secs(1),
                end: at + Duration::from_secs(2),
            }],
        }
    }

    fn read(store: &Store) -> Option<Reading> {
        store.db.reading(store.owner, "abc").unwrap()
    }

    fn video(store: &Store) -> VideoProject {
        let details = ChannelDetails::validate(ChannelDraft {
            name: "Space".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
        let channel = Channel::new(store.owner, store.project, details);
        ChannelRepository::save(&store.db, &channel).unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        let mut theme = Theme::suggested(
            store.owner,
            channel.id,
            Niche::new("space").unwrap(),
            ThemeIdea::new("The lost probe", "").unwrap(),
            at,
            0,
            None,
        );
        store.db.save_themes(std::slice::from_ref(&theme)).unwrap();
        let video = theme.approve(at).unwrap();
        store.db.start_project(&theme, &video).unwrap();
        video
    }

    fn media(
        store: &Store,
        video: &VideoProject,
        kind: MediaKind,
        source: AssetSource,
    ) -> MediaAsset {
        let id = MediaAssetId::new();
        let asset = MediaAsset {
            id,
            project: video.id,
            owner: store.owner,
            kind,
            source,
            file: MediaAsset::file_name(id, "talk.mp4"),
            name: "talk.mp4".into(),
            duration: Duration::from_secs(60),
            picture: (kind == MediaKind::Video).then(|| PictureSize::new(1920, 1080)),
            imported_at: SystemTime::UNIX_EPOCH + Duration::from_secs(5),
        };
        store.db.save_media_asset(&asset).unwrap();
        asset
    }

    fn with_source() -> (Store, SourceVideoId) {
        let store = store();
        let held = source(&store, Some(store.project), 1);
        store.db.save_source_video(&held).unwrap();
        (store, held.id)
    }

    #[test]
    fn a_reading_reads_back_part_by_part() {
        let (store, _) = with_source();
        assert_eq!(read(&store), None);
        let (late, early) = (part(3600, 7200, Some(3)), part(0, 3600, Some(1)));
        for part in [&late, &early] {
            assert!(
                store
                    .db
                    .save_reading_part(store.owner, "abc", part)
                    .unwrap()
            );
        }
        let shots = ReadingShots {
            range: seconds(0, 600),
            changes: vec![Duration::from_millis(1500)],
        };
        assert!(
            store
                .db
                .save_reading_shots(store.owner, "abc", &shots)
                .unwrap()
        );
        let named = Speaker {
            number: 3,
            name: Some("Ana".into()),
            same_as: Some(1),
        };
        store
            .db
            .save_speakers(store.owner, "abc", std::slice::from_ref(&named))
            .unwrap();
        let reading = read(&store).unwrap();
        assert_eq!(reading.parts, [early, late]);
        assert_eq!(reading.shots, [shots]);
        assert_eq!(
            reading.speakers,
            [
                Speaker {
                    number: 1,
                    name: None,
                    same_as: None
                },
                named
            ]
        );
        assert_eq!(
            store.db.read_stretches(store.owner).unwrap(),
            HashMap::from([("abc".to_owned(), reading.stretches())])
        );
    }

    #[test]
    fn nothing_is_kept_of_a_file_nobody_uses() {
        let store = store();
        assert!(
            !store
                .db
                .save_reading_part(store.owner, "abc", &part(0, 60, None))
                .unwrap()
        );
        assert!(store.db.read_stretches(store.owner).unwrap().is_empty());
    }

    #[test]
    fn a_reading_goes_with_the_last_source_of_its_file() {
        let (store, first) = with_source();
        let mut second = source(&store, None, 2);
        store.db.save_source_video(&second).unwrap();
        let save = || {
            store
                .db
                .save_reading_part(store.owner, "abc", &part(0, 60, Some(1)))
                .unwrap()
        };
        assert!(save());
        store.db.delete_source_video(first).unwrap();
        assert!(read(&store).is_some());
        // Given another file.
        second.file.fingerprint = "other".into();
        store.db.save_source_video(&second).unwrap();
        assert_eq!(read(&store), None);
        // With its project, and every part with it.
        let third = source(&store, Some(store.project), 3);
        store.db.save_source_video(&third).unwrap();
        assert!(save());
        store.db.delete_project(store.project, &[]).unwrap();
        assert_eq!(read(&store), None);
        for table in ["reading", "reading_part", "reading_speaker"] {
            let left: i64 = store
                .db
                .conn()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(left, 0, "{table}");
        }
    }

    #[test]
    fn footage_in_a_video_keeps_the_reading_of_its_file_too() {
        let (store, first) = with_source();
        let video = video(&store);
        let footage = media(&store, &video, MediaKind::Video, AssetSource::Imported);
        // Footage of a bank's, or music, has no map.
        for (kind, source) in [
            (MediaKind::Video, AssetSource::Found),
            (MediaKind::Audio, AssetSource::Imported),
        ] {
            media(&store, &video, kind, source);
        }
        let unseen = store.db.unseen_footage(store.owner).unwrap();
        assert_eq!(unseen, std::slice::from_ref(&footage));
        let file = |fingerprint: &str| FootageFile {
            asset: footage.id,
            owner: store.owner,
            fingerprint: fingerprint.into(),
            silent: false,
        };
        assert!(store.db.save_footage_file(&file("abc")).unwrap());
        assert_eq!(
            store.db.footage_file(footage.id).unwrap(),
            Some(file("abc"))
        );
        assert!(store.db.unseen_footage(store.owner).unwrap().is_empty());
        let save = || {
            store
                .db
                .save_reading_part(store.owner, "abc", &part(0, 60, Some(1)))
                .unwrap()
        };
        assert!(save());
        store.db.delete_source_video(first).unwrap();
        assert!(read(&store).is_some());
        // Another file in its place.
        assert!(store.db.save_footage_file(&file("other")).unwrap());
        assert_eq!(read(&store), None);
        assert!(!save());
        // Read with no source at all, and gone with its video.
        assert!(store.db.save_footage_file(&file("abc")).unwrap());
        assert!(save());
        store.db.delete_project(store.project, &[]).unwrap();
        assert_eq!(read(&store), None);
        assert_eq!(store.db.footage_file(footage.id).unwrap(), None);
        assert!(!store.db.save_footage_file(&file("abc")).unwrap());
    }
}
