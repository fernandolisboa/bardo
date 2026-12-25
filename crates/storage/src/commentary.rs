//! Excerpts for commentary (#479): the `commentary_excerpt` table. A clip of
//! the saved cut names the one it plays, and saving a cut writes what each
//! plays of its file.

use std::time::Duration;

use bardo_domain::{
    CommentaryExcerpt, CommentaryExcerptId, CommentaryExcerptRepository, ExcerptSound,
    MediaAssetId, Placing, Purpose, PurposeKind, RepositoryError, SavedTimeline, SourceRange,
    TiedSentence, VideoProjectId,
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::timeline::{invalid, tenths};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

/// A tie as stored.
#[derive(Serialize, Deserialize)]
struct StoredTie {
    text: String,
    place: usize,
}

fn stretches_json(stretches: &[SourceRange]) -> Result<String, RepositoryError> {
    let nanos = |time: Duration| u64::try_from(time.as_nanos()).map_err(boxed);
    let stretches = stretches
        .iter()
        .map(|stretch| Ok([nanos(stretch.start)?, nanos(stretch.end)?]))
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    serde_json::to_string(&stretches).map_err(boxed)
}

pub(crate) fn insert_excerpt(
    conn: &Connection,
    excerpt: &CommentaryExcerpt,
) -> Result<(), RepositoryError> {
    let ties: Vec<StoredTie> = excerpt
        .ties
        .iter()
        .map(|tie| StoredTie {
            text: tie.text.clone(),
            place: tie.place,
        })
        .collect();
    conn.execute(
        "INSERT INTO commentary_excerpt (id, project_id, asset_id, stretches, purpose,
                                         purpose_words, ties, placing, created_at, sound,
                                         sound_gain_tenths)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (id) DO UPDATE SET
             stretches = excluded.stretches, purpose = excluded.purpose,
             purpose_words = excluded.purpose_words, ties = excluded.ties,
             placing = excluded.placing, sound = excluded.sound,
             sound_gain_tenths = excluded.sound_gain_tenths",
        params![
            excerpt.id.to_string(),
            excerpt.project.to_string(),
            excerpt.asset.to_string(),
            stretches_json(&excerpt.stretches)?,
            excerpt.purpose.kind.map(PurposeKind::code),
            excerpt.purpose.words(),
            serde_json::to_string(&ties).map_err(boxed)?,
            excerpt.placing.code(),
            to_unix_millis(excerpt.created_at),
            excerpt.sound.on,
            excerpt.sound.gain.tenths(),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

/// Writes what the clips of `cut` play of each excerpt they name, and what
/// it sounds like.
pub(crate) fn follow_cut(conn: &Connection, cut: &SavedTimeline) -> Result<(), RepositoryError> {
    for (excerpt, stretches) in cut.excerpt_stretches() {
        let sound = cut.excerpt_sound(excerpt).unwrap_or_default();
        conn.execute(
            "UPDATE commentary_excerpt SET stretches = ?3, sound = ?4, sound_gain_tenths = ?5
             WHERE id = ?1 AND project_id = ?2",
            params![
                excerpt.to_string(),
                cut.project.to_string(),
                stretches_json(&stretches)?,
                sound.on,
                sound.gain.tenths(),
            ],
        )
        .map_err(boxed)?;
    }
    Ok(())
}

impl CommentaryExcerptRepository for Database {
    fn commentary_excerpts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<CommentaryExcerpt>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT id, asset_id, stretches, purpose, purpose_words, ties, placing, created_at,
                        sound, sound_gain_tenths
                 FROM commentary_excerpt WHERE project_id = ?1
                 ORDER BY created_at, rowid",
            )
            .map_err(boxed)?;
        let rows = statement
            .query_map([project.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    (row.get::<_, bool>(8)?, row.get::<_, i64>(9)?),
                ))
            })
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        rows.into_iter()
            .map(
                |(id, asset, stretches, purpose, words, ties, placing, created_at, (on, gain))| {
                    let stretches: Vec<[u64; 2]> =
                        serde_json::from_str(&stretches).map_err(boxed)?;
                    let ties: Vec<StoredTie> = serde_json::from_str(&ties).map_err(boxed)?;
                    let kind = purpose
                        .map(|code| {
                            PurposeKind::from_code(&code)
                                .ok_or_else(|| invalid("an excerpt of an unknown purpose"))
                        })
                        .transpose()?;
                    Ok(CommentaryExcerpt {
                        id: CommentaryExcerptId::from(uuid(&id)?),
                        project,
                        asset: MediaAssetId::from(uuid(&asset)?),
                        stretches: stretches
                            .into_iter()
                            .map(|[start, end]| SourceRange {
                                start: Duration::from_nanos(start),
                                end: Duration::from_nanos(end),
                            })
                            .collect(),
                        purpose: Purpose::new(kind, &words)
                            .ok_or_else(|| invalid("an excerpt's purpose is too long"))?,
                        ties: ties
                            .into_iter()
                            .map(|tie| TiedSentence {
                                text: tie.text,
                                place: tie.place,
                            })
                            .collect(),
                        placing: Placing::from_code(&placing)
                            .ok_or_else(|| invalid("an excerpt placed in an unknown way"))?,
                        sound: ExcerptSound {
                            on,
                            gain: tenths(gain)?,
                        },
                        created_at: from_unix_millis(created_at),
                    })
                },
            )
            .collect()
    }

    fn save_commentary_excerpts(
        &self,
        excerpts: &[CommentaryExcerpt],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for excerpt in excerpts {
            insert_excerpt(&tx, excerpt)?;
        }
        tx.commit().map_err(boxed)
    }

    fn remove_commentary_excerpt(&self, id: CommentaryExcerptId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM commentary_excerpt WHERE id = ?1",
                [id.to_string()],
            )
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        AspectRatio, AssetSource, BasisKind, CutBasis, Decibels, Declaration, DeclarationDraft,
        Finish, Framing, MediaAsset, MediaAssetRepository, MediaKind, MediaRightsRepository, Mix,
        NarrationId, Picture, PictureSize, ProfileId, SavedVideoItem, ScenePlanId, ShotWindows,
        TimelineRepository, Touches,
    };

    use super::*;
    use crate::media::tests::project;

    fn time(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    /// Footage of `project` declared as commentary of a film.
    pub(crate) fn film(db: &Database, project: VideoProjectId, owner: ProfileId) -> MediaAsset {
        let id = MediaAssetId::new();
        let asset = MediaAsset {
            id,
            project,
            owner,
            kind: MediaKind::Video,
            source: AssetSource::Imported,
            file: MediaAsset::file_name(id, "film.mp4"),
            name: "film.mp4".into(),
            duration: Duration::from_secs(5_400),
            picture: Some(PictureSize::new(1440, 1080)),
            imported_at: time(1_000),
        };
        let declaration = Declaration::new(
            id,
            project,
            &DeclarationDraft {
                basis: BasisKind::Commentary,
                detail: "Nosferatu, F. W. Murnau, 1922".into(),
                credit_line: "Nosferatu (1922)".into(),
                notice: String::new(),
                confirmed: true,
            },
            time(2_000),
        )
        .unwrap();
        db.save_declared_import(&asset, &declaration).unwrap();
        asset
    }

    pub(crate) fn excerpt(film: &MediaAsset, from: u64) -> CommentaryExcerpt {
        CommentaryExcerpt {
            purpose: Purpose::new(Some(PurposeKind::Criticised), "the shadow").unwrap(),
            ties: vec![TiedSentence {
                text: "The shadow does it for him.".into(),
                place: 7,
            }],
            ..CommentaryExcerpt::picked(
                film.project,
                film.id,
                SourceRange {
                    start: Duration::from_secs(from),
                    end: Duration::from_secs(from + 9),
                },
                Placing::InPause,
                time(from),
            )
        }
    }

    /// What the clips of [`cut`] make their excerpts sound like.
    pub(crate) const LOUD: ExcerptSound = ExcerptSound {
        on: true,
        gain: Decibels::from_tenths(-35),
    };

    /// A cut that plays `clips` of `film`: the excerpt each names, and the
    /// seconds it starts at and lasts.
    pub(crate) fn cut(
        film: &MediaAsset,
        clips: &[(Option<CommentaryExcerptId>, u64, u64)],
    ) -> SavedTimeline {
        SavedTimeline {
            project: film.project,
            owner: film.owner,
            basis: CutBasis::Plan {
                scene_plan: ScenePlanId::new(),
                narration: NarrationId::new(),
            },
            video: clips
                .iter()
                .map(|&(excerpt, start, duration)| SavedVideoItem {
                    picture: Picture::Footage(film.file.clone()),
                    start: Duration::from_secs(start),
                    duration: Duration::from_secs(duration),
                    framing: Framing::Fit,
                    transition: None,
                    motion: None,
                    kept_as_is: false,
                    excerpt,
                    sound: excerpt.map_or(ExcerptSound::default(), |_| LOUD),
                })
                .collect(),
            narration_items: Vec::new(),
            music_items: Vec::new(),
            sfx_items: Vec::new(),
            mix: Mix::default(),
            captions: None,
            aspect: AspectRatio::Landscape,
            finish: Finish::None,
            windows: ShotWindows::new(),
            touches: Touches::default(),
            parts: Vec::new(),
            updated_at: time(9_000),
        }
    }

    #[test]
    fn excerpts_are_kept_and_changed_in_place() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let film = film(&db, project.id, project.owner);
        let (mut first, second) = (excerpt(&film, 100), excerpt(&film, 200));
        db.save_commentary_excerpts(&[second.clone(), first.clone()])
            .unwrap();
        assert_eq!(
            db.commentary_excerpts(project.id).unwrap(),
            [first.clone(), second.clone()]
        );
        first.purpose = Purpose::default();
        first.ties.clear();
        first.placing = Placing::OverVoice;
        first.sound = LOUD;
        db.save_commentary_excerpts(std::slice::from_ref(&first))
            .unwrap();
        db.remove_commentary_excerpt(second.id).unwrap();
        assert_eq!(db.commentary_excerpts(project.id).unwrap(), [first]);
        assert_eq!(
            db.commentary_excerpts(VideoProjectId::new()).unwrap(),
            Vec::new()
        );
    }

    #[test]
    fn saving_a_cut_writes_what_its_excerpts_play() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let film = film(&db, project.id, project.owner);
        let (played, other) = (excerpt(&film, 100), excerpt(&film, 200));
        db.save_commentary_excerpts(&[played.clone(), other.clone()])
            .unwrap();
        // Two halves that play on, and one from elsewhere.
        let saved = cut(
            &film,
            &[
                (Some(played.id), 101, 2),
                (Some(played.id), 103, 1),
                (None, 5, 5),
                (Some(played.id), 300, 4),
            ],
        );
        db.save_timeline(&saved).unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
        let kept = db.commentary_excerpts(project.id).unwrap();
        let stretch = |start, end| SourceRange {
            start: Duration::from_secs(start),
            end: Duration::from_secs(end),
        };
        assert_eq!(kept[0].stretches, [stretch(101, 104), stretch(300, 304)]);
        assert_eq!(kept[0].sound, LOUD);
        assert_eq!(kept[1], other);
        // A cut that plays none leaves them as they were.
        db.save_timeline(&cut(&film, &[(None, 0, 1)])).unwrap();
        assert_eq!(db.commentary_excerpts(project.id).unwrap(), kept);
    }

    #[test]
    fn a_cut_names_no_excerpt_that_is_not_there() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let film = film(&db, project.id, project.owner);
        assert!(
            db.save_timeline(&cut(&film, &[(Some(CommentaryExcerptId::new()), 0, 1)]))
                .is_err()
        );
        let played = excerpt(&film, 100);
        db.save_commentary_excerpts(std::slice::from_ref(&played))
            .unwrap();
        db.save_timeline(&cut(&film, &[(Some(played.id), 0, 1)]))
            .unwrap();
        db.remove_commentary_excerpt(played.id).unwrap();
        let saved = db.saved_timeline(project.id).unwrap().unwrap();
        assert_eq!(saved.video[0].excerpt, None);
    }

    #[test]
    fn excerpts_go_with_their_file_and_with_their_video() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let (one, two) = (
            film(&db, project.id, project.owner),
            film(&db, project.id, project.owner),
        );
        let kept = excerpt(&two, 100);
        db.save_commentary_excerpts(&[excerpt(&one, 100), kept.clone()])
            .unwrap();
        db.remove_media_asset(project.id, one.id).unwrap();
        assert_eq!(
            db.commentary_excerpts(project.id).unwrap(),
            std::slice::from_ref(&kept)
        );
        db.save_timeline(&cut(&two, &[(Some(kept.id), 0, 1)]))
            .unwrap();
        db.conn()
            .execute(
                "DELETE FROM video_project WHERE id = ?1",
                [project.id.to_string()],
            )
            .unwrap();
        assert_eq!(db.commentary_excerpts(project.id).unwrap(), Vec::new());
        assert!(db.media_assets(project.id).unwrap().is_empty());
    }
}
