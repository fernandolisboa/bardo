//! What a narrator says before a highlight or after it (#715): one row to
//! each end of a video, with its reading once it has one.

use bardo_domain::{
    NarratedPart, NarratedPartRepository, PartBackdrop, PartBasis, PartKind, PartPlace, Provider,
    ReadPart, ReadWord, RepositoryError, VideoProjectId, VoiceRef,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::timeline::{duration, nanos};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

/// A reading as stored.
#[derive(Serialize, Deserialize)]
struct StoredRead {
    file: String,
    text: String,
    narrator: String,
    provider: String,
    voice: String,
    voice_name: String,
    model: String,
    #[serde(default)]
    realistic: bool,
    length_ns: i64,
    /// Each word: its text, when it starts and when it ends.
    words: Vec<(String, i64, i64)>,
    /// Unix time in milliseconds.
    read_at: i64,
}

impl StoredRead {
    fn of(read: &ReadPart) -> Result<Self, RepositoryError> {
        Ok(Self {
            file: read.file.clone(),
            text: read.text.clone(),
            narrator: read.narrator.clone(),
            provider: read.voice.provider().code().to_owned(),
            voice: read.voice.id().to_owned(),
            voice_name: read.voice.name().to_owned(),
            model: read.model.clone(),
            realistic: read.realistic,
            length_ns: nanos(read.length)?,
            words: read
                .words
                .iter()
                .map(|word| Ok((word.text.clone(), nanos(word.start)?, nanos(word.end)?)))
                .collect::<Result<_, RepositoryError>>()?,
            read_at: to_unix_millis(read.read_at),
        })
    }

    fn read(self) -> Result<ReadPart, RepositoryError> {
        let provider: Provider = self.provider.parse().map_err(boxed)?;
        Ok(ReadPart {
            voice: VoiceRef::new(provider, &self.voice, &self.voice_name).map_err(boxed)?,
            file: self.file,
            text: self.text,
            narrator: self.narrator,
            model: self.model,
            realistic: self.realistic,
            length: duration(self.length_ns)?,
            words: self
                .words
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
            read_at: from_unix_millis(self.read_at),
        })
    }
}

impl NarratedPartRepository for Database {
    fn narrated_parts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<NarratedPart>, RepositoryError> {
        let mut parts = Vec::new();
        for place in PartPlace::ALL {
            let row = self
                .conn()
                .query_row(
                    "SELECT profile_id, kind, backdrop, narrator_id, text, basis, straight_on, read
                     FROM narrated_part WHERE project_id = ?1 AND place = ?2",
                    params![project.to_string(), place.code()],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            (row.get::<_, String>(1)?, row.get::<_, String>(2)?),
                            row.get::<_, Option<String>>(3)?,
                            (row.get(4)?, row.get::<_, String>(5)?),
                            row.get(6)?,
                            row.get::<_, Option<String>>(7)?,
                        ))
                    },
                )
                .optional()
                .map_err(boxed)?;
            let Some((owner, (kind, backdrop), narrator, (text, basis), straight_on, read)) = row
            else {
                continue;
            };
            parts.push(NarratedPart {
                project,
                owner: Uuid::parse_str(&owner).map_err(boxed)?.into(),
                place,
                kind: PartKind::from_code(&kind).unwrap_or_default(),
                backdrop: PartBackdrop::from_code_or_default(&backdrop),
                narrator: narrator
                    .map(|id| Uuid::parse_str(&id))
                    .transpose()
                    .map_err(boxed)?
                    .map(Into::into),
                text,
                basis: PartBasis::from_json(&basis),
                straight_on,
                read: read
                    .map(|json| {
                        serde_json::from_str::<StoredRead>(&json)
                            .map_err(boxed)?
                            .read()
                    })
                    .transpose()?,
            });
        }
        Ok(parts)
    }

    fn save_narrated_part(&self, part: &NarratedPart) -> Result<bool, RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let kept = write_part(&tx, part)?;
        tx.commit().map_err(boxed)?;
        Ok(kept)
    }

    fn remove_narrated_part(
        &self,
        project: VideoProjectId,
        place: PartPlace,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM narrated_part WHERE project_id = ?1 AND place = ?2",
                params![project.to_string(), place.code()],
            )
            .map(drop)
            .map_err(boxed)
    }
}

/// Writes `part`, inside `tx`; `false` when its video is gone.
pub(crate) fn write_part(
    tx: &rusqlite::Transaction<'_>,
    part: &NarratedPart,
) -> Result<bool, RepositoryError> {
    let read = part.read.as_ref().map(StoredRead::of).transpose()?;
    let read = read
        .map(|read| serde_json::to_string(&read).map_err(boxed))
        .transpose()?;
    // The video's row decides: one deleted meanwhile takes nothing. A
    // narrator deleted meanwhile leaves the video's own.
    tx.execute(
        "INSERT INTO narrated_part
             (project_id, place, profile_id, kind, backdrop, narrator_id, text, basis,
              straight_on, read)
         SELECT id, ?2, ?3, ?4, ?5, (SELECT id FROM persona WHERE id = ?6), ?7, ?8, ?9, ?10
         FROM video_project WHERE id = ?1
         ON CONFLICT (project_id, place) DO UPDATE SET
             kind = excluded.kind, backdrop = excluded.backdrop,
             narrator_id = excluded.narrator_id, text = excluded.text,
             basis = excluded.basis, straight_on = excluded.straight_on,
             read = excluded.read",
        params![
            part.project.to_string(),
            part.place.code(),
            part.owner.to_string(),
            part.kind.code(),
            part.backdrop.code(),
            part.narrator.map(|id| id.to_string()),
            part.text,
            part.basis.to_json(),
            part.straight_on,
            read,
        ],
    )
    .map(|rows| rows > 0)
    .map_err(boxed)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::timeline::tests::project;

    #[test]
    fn a_part_is_kept_at_its_end_of_the_video_with_its_reading() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        assert!(db.narrated_parts(video.id).unwrap().is_empty());
        let mut closing = NarratedPart::new(video.id, video.owner, PartPlace::Closing);
        closing.kind = PartKind::View;
        closing.backdrop = PartBackdrop::Muted;
        assert!(db.save_narrated_part(&closing).unwrap());
        let mut opening = NarratedPart {
            kind: PartKind::Question,
            text: "Quem lê um primeiro livro?".into(),
            basis: PartBasis::Said(vec!["Ninguém leria.".into()]),
            straight_on: true,
            ..NarratedPart::new(video.id, video.owner, PartPlace::Opening)
        };
        assert!(db.save_narrated_part(&opening).unwrap());
        // Read, it is saved again in its place.
        opening.read = Some(ReadPart {
            file: "narrated-opening-1.mp3".into(),
            text: opening.text.clone(),
            narrator: "Marina".into(),
            voice: VoiceRef::new(Provider::Gemini, "Kore", "Kore").unwrap(),
            model: "a-model".into(),
            realistic: true,
            length: Duration::from_nanos(2_345_678_901),
            words: vec![ReadWord {
                text: "Quem".into(),
                start: Duration::from_nanos(100_000_001),
                end: Duration::from_nanos(300_000_001),
                speaker: None,
            }],
            read_at: SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_000),
        });
        assert!(db.save_narrated_part(&opening).unwrap());
        assert_eq!(db.narrated_parts(video.id).unwrap(), [opening, closing]);

        db.remove_narrated_part(video.id, PartPlace::Opening)
            .unwrap();
        assert_eq!(db.narrated_parts(video.id).unwrap().len(), 1);
        // A video that is gone keeps nothing.
        let nobody = NarratedPart::new(VideoProjectId::new(), video.owner, PartPlace::Opening);
        assert!(!db.save_narrated_part(&nobody).unwrap());
    }
}
