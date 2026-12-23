//! Soundtracks (#714): music kept to lay under highlights, its sound with
//! the records, so a backup without media has it too.

use std::time::{Duration, SystemTime};

use bardo_domain::{
    ComposedFrom, ProfileId, RepositoryError, Soundtrack, SoundtrackId, SoundtrackKept,
    SoundtrackRepository,
};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::timeline::{duration, nanos};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

/// Everything but the sound, which is large and seldom wanted.
const SELECT: &str = "SELECT id, profile_id, name, extension, duration_ns, provider, model, \
     prompt, asked_ms, structure, heard_at, added_at FROM soundtrack";

/// A row as stored: who it is, then what it is, then how it was composed.
struct TrackRow {
    id: String,
    owner: String,
    name: String,
    extension: String,
    duration: i64,
    composed: Option<(String, String, String, i64)>,
    structure: Option<String>,
    heard_at: Option<i64>,
    added_at: i64,
}

impl TrackRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let composed = match row.get::<_, Option<String>>(5)? {
            Some(provider) => Some((provider, row.get(6)?, row.get(7)?, row.get(8)?)),
            None => None,
        };
        Ok(Self {
            id: row.get(0)?,
            owner: row.get(1)?,
            name: row.get(2)?,
            extension: row.get(3)?,
            duration: row.get(4)?,
            composed,
            structure: row.get(9)?,
            heard_at: row.get(10)?,
            added_at: row.get(11)?,
        })
    }

    fn into_soundtrack(self) -> Result<Soundtrack, RepositoryError> {
        let structure = self.structure;
        Ok(Soundtrack {
            id: Uuid::parse_str(&self.id).map_err(boxed)?.into(),
            owner: Uuid::parse_str(&self.owner).map_err(boxed)?.into(),
            name: self.name,
            extension: self.extension,
            duration: duration(self.duration)?,
            composed: self
                .composed
                .map(|(provider, model, prompt, asked)| {
                    Ok::<_, RepositoryError>(ComposedFrom {
                        provider: provider.parse().map_err(boxed)?,
                        model,
                        prompt,
                        length: Duration::from_millis(u64::try_from(asked).unwrap_or_default()),
                        structure,
                    })
                })
                .transpose()?,
            heard_at: self.heard_at.map(from_unix_millis),
            added_at: from_unix_millis(self.added_at),
        })
    }
}

impl SoundtrackRepository for Database {
    fn soundtracks(&self, owner: ProfileId) -> Result<Vec<Soundtrack>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(&format!(
                "{SELECT} WHERE profile_id = ?1 ORDER BY added_at DESC, rowid DESC"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], TrackRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(TrackRow::into_soundtrack).collect()
    }

    fn soundtrack(&self, id: SoundtrackId) -> Result<Option<Soundtrack>, RepositoryError> {
        self.conn()
            .query_row(
                &format!("{SELECT} WHERE id = ?1"),
                [id.to_string()],
                TrackRow::read,
            )
            .optional()
            .map_err(boxed)?
            .map(TrackRow::into_soundtrack)
            .transpose()
    }

    fn soundtrack_audio(&self, id: SoundtrackId) -> Result<Option<Vec<u8>>, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT audio FROM soundtrack WHERE id = ?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)
    }

    fn add_soundtrack(&self, soundtrack: &Soundtrack, audio: &[u8]) -> Result<(), RepositoryError> {
        let composed = soundtrack.composed.as_ref();
        self.conn()
            .execute(
                "INSERT INTO soundtrack (id, profile_id, name, extension, duration_ns, provider,
                     model, prompt, asked_ms, structure, heard_at, added_at, audio)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT (id) DO NOTHING",
                params![
                    soundtrack.id.to_string(),
                    soundtrack.owner.to_string(),
                    soundtrack.name,
                    soundtrack.extension,
                    nanos(soundtrack.duration)?,
                    composed.map(|from| from.provider.code()),
                    composed.map(|from| &from.model),
                    composed.map(|from| &from.prompt),
                    composed.map(|from| from.length.as_millis() as i64),
                    composed.and_then(|from| from.structure.as_ref()),
                    soundtrack.heard_at.map(to_unix_millis),
                    to_unix_millis(soundtrack.added_at),
                    audio,
                ],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn hear_soundtrack(&self, id: SoundtrackId, at: SystemTime) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE soundtrack SET heard_at = ?2 WHERE id = ?1 AND heard_at IS NULL",
                params![id.to_string(), to_unix_millis(at)],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn delete_soundtrack(&self, owner: ProfileId, id: SoundtrackId) -> Result<(), SoundtrackKept> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let awaited: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM highlight_video
                 WHERE soundtrack_id = ?1 AND soundtrack_file IS NULL)",
                [id.to_string()],
                |row| row.get(0),
            )
            .map_err(boxed)?;
        if awaited {
            return Err(SoundtrackKept::Awaited);
        }
        tx.execute(
            "DELETE FROM soundtrack WHERE id = ?1 AND profile_id = ?2",
            [id.to_string(), owner.to_string()],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bardo_domain::{HighlightVideoRepository, Provider};

    use super::*;
    use crate::highlight_video::tests::made;

    pub(crate) fn soundtrack(owner: ProfileId, name: &str, added: u64) -> Soundtrack {
        Soundtrack {
            id: SoundtrackId::new(),
            owner,
            name: name.into(),
            extension: "mp3".into(),
            duration: Duration::from_millis(61_234),
            composed: None,
            heard_at: None,
            added_at: SystemTime::UNIX_EPOCH + Duration::from_secs(added),
        }
    }

    #[test]
    fn a_soundtrack_keeps_its_sound_and_how_it_came_to_be() {
        let made = made();
        let (db, owner) = (&made.store.db, made.store.owner);
        let imported = soundtrack(owner, "Mine", 1);
        let composed = Soundtrack {
            composed: Some(ComposedFrom {
                provider: Provider::Gemini,
                model: "lyria".into(),
                prompt: "calm piano".into(),
                length: Duration::from_secs(60),
                structure: Some("[Intro]".into()),
            }),
            ..soundtrack(owner, "Made", 2)
        };
        db.add_soundtrack(&imported, b"one").unwrap();
        db.add_soundtrack(&composed, b"two").unwrap();
        // A resumed job adds the same one again.
        db.add_soundtrack(&composed, b"other").unwrap();
        assert_eq!(
            db.soundtracks(owner).unwrap(),
            [composed.clone(), imported.clone()]
        );
        assert!(db.soundtracks(ProfileId::new()).unwrap().is_empty());
        assert_eq!(
            db.soundtrack_audio(composed.id).unwrap().unwrap(),
            b"two".to_vec()
        );
        let first = SystemTime::UNIX_EPOCH + Duration::from_secs(9);
        db.hear_soundtrack(composed.id, first).unwrap();
        db.hear_soundtrack(composed.id, first + Duration::from_secs(9))
            .unwrap();
        let heard = db.soundtrack(composed.id).unwrap().unwrap();
        assert_eq!(heard.heard_at, Some(first));
    }

    #[test]
    fn one_a_video_waits_for_stays_and_one_it_has_a_copy_of_can_go() {
        let made = made();
        let (db, owner) = (&made.store.db, made.store.owner);
        let track = soundtrack(owner, "Mine", 1);
        db.add_soundtrack(&track, b"one").unwrap();
        let project = made.video.project;
        db.save_highlight_soundtrack(project, Some(track.id), None)
            .unwrap();
        assert!(matches!(
            db.delete_soundtrack(owner, track.id),
            Err(SoundtrackKept::Awaited)
        ));
        db.save_highlight_soundtrack(project, Some(track.id), Some("media-1.mp3"))
            .unwrap();
        db.delete_soundtrack(ProfileId::new(), track.id).unwrap();
        assert!(db.soundtrack(track.id).unwrap().is_some(), "not theirs");
        db.delete_soundtrack(owner, track.id).unwrap();
        assert_eq!(db.soundtrack(track.id).unwrap(), None);
        let video = db.highlight_video(project).unwrap().unwrap();
        assert_eq!(video.soundtrack, None);
        assert_eq!(video.soundtrack_file.as_deref(), Some("media-1.mp3"));
    }
}
