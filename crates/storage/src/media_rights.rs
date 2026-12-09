//! Licence records, declared imports and derived-clip links (#439,
//! migration 0104): what a project may do with media it did not make.

use bardo_domain::{
    Basis, BasisKind, Declaration, DerivedLink, LicenceCode, LicenceCondition, LicenceMapping,
    LicenceRecord, LicenceRecordId, MediaAsset, MediaAssetId, MediaRights, MediaRightsRepository,
    RepositoryError, VideoProjectId,
};
use rusqlite::{Connection, params};
use uuid::Uuid;

use crate::media::insert_asset;
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

/// A stored value Bardo does not know.
#[derive(Debug, thiserror::Error)]
#[error("unknown stored value: {0}")]
struct Unknown(String);

fn unknown(value: &str) -> RepositoryError {
    boxed(Unknown(value.to_owned()))
}

fn joined(codes: impl Iterator<Item = String>) -> String {
    codes.collect::<Vec<_>>().join(",")
}

pub(crate) fn insert_record(
    conn: &Connection,
    record: &LicenceRecord,
) -> Result<(), RepositoryError> {
    let mapping = record.mapping.as_ref();
    conn.execute(
        "INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page,
                                     raw_licence, title, author, author_page, licence, stated,
                                     mapped_by, mapped_version, mapped_value, credit_line,
                                     conditions, found_at, downloaded_at, size, checksum)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                 ?18, ?19, ?20, ?21)",
        params![
            record.id.to_string(),
            record.project.to_string(),
            record.asset.to_string(),
            record.bank,
            record.result_id,
            record.page,
            record.raw_licence,
            record.title,
            record.author,
            record.author_page,
            record.licence.code(),
            joined(record.stated.iter().map(|code| code.code())),
            mapping.map(|m| m.description.as_str()),
            mapping.map(|m| m.version.as_str()),
            mapping.map(|m| m.raw_value.as_str()),
            record.credit_line,
            joined(record.conditions.iter().map(|c| c.code().to_owned())),
            to_unix_millis(record.found_at),
            to_unix_millis(record.downloaded_at),
            i64::try_from(record.size).map_err(boxed)?,
            record.checksum,
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

pub(crate) fn insert_declaration(
    conn: &Connection,
    declaration: &Declaration,
) -> Result<(), RepositoryError> {
    conn.execute(
        "INSERT INTO declared_import (asset_id, project_id, basis, detail, credit_line, notice,
                                      declared_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (asset_id) DO UPDATE SET
             basis = excluded.basis,
             detail = excluded.detail,
             credit_line = excluded.credit_line,
             notice = excluded.notice,
             declared_at = excluded.declared_at",
        params![
            declaration.asset.to_string(),
            declaration.project.to_string(),
            declaration.basis.kind().code(),
            declaration.basis.detail(),
            declaration.credit_line,
            declaration.notice,
            to_unix_millis(declaration.declared_at),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

pub(crate) fn insert_derived(conn: &Connection, link: &DerivedLink) -> Result<(), RepositoryError> {
    conn.execute(
        "INSERT OR IGNORE INTO derived_clip (project_id, clip_file, record_id)
         VALUES (?1, ?2, ?3)",
        params![link.project.to_string(), link.file, link.record.to_string()],
    )
    .map_err(boxed)?;
    Ok(())
}

/// Saves every row of `rights`, as a version's copy does.
pub(crate) fn insert_rights(
    conn: &Connection,
    rights: &MediaRights,
) -> Result<(), RepositoryError> {
    for record in &rights.licences {
        insert_record(conn, record)?;
    }
    for declaration in &rights.declarations {
        insert_declaration(conn, declaration)?;
    }
    for link in &rights.derived {
        insert_derived(conn, link)?;
    }
    for asset in &rights.on_screen {
        insert_on_screen(conn, *asset)?;
    }
    Ok(())
}

/// Turns *Credit on screen while it plays* on for `asset`, in its own
/// project.
fn insert_on_screen(conn: &Connection, asset: MediaAssetId) -> Result<(), RepositoryError> {
    conn.execute(
        "INSERT OR IGNORE INTO credit_on_screen (asset_id, project_id)
         SELECT id, project_id FROM media_asset WHERE id = ?1",
        [asset.to_string()],
    )
    .map_err(boxed)?;
    Ok(())
}

fn on_screen(
    conn: &Connection,
    project: VideoProjectId,
) -> Result<Vec<MediaAssetId>, RepositoryError> {
    let mut statement = conn
        .prepare("SELECT asset_id FROM credit_on_screen WHERE project_id = ?1 ORDER BY asset_id")
        .map_err(boxed)?;
    let rows = statement
        .query_map([project.to_string()], |row| row.get::<_, String>(0))
        .map_err(boxed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(boxed)?;
    rows.iter()
        .map(|asset| Ok(MediaAssetId::from(uuid(asset)?)))
        .collect()
}

fn codes<T>(text: &str, read: impl Fn(&str) -> Option<T>) -> Result<Vec<T>, RepositoryError> {
    text.split(',')
        .filter(|code| !code.is_empty())
        .map(|code| read(code).ok_or_else(|| unknown(code)))
        .collect()
}

fn licence(code: &str) -> Option<LicenceCode> {
    code.parse().ok()
}

fn licence_records(
    conn: &Connection,
    project: VideoProjectId,
) -> Result<Vec<LicenceRecord>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT id, asset_id, bank, result_id, page, raw_licence, title, author,
                    author_page, licence, stated, mapped_by, mapped_version, mapped_value,
                    credit_line, conditions, found_at, downloaded_at, size, checksum
             FROM licence_record WHERE project_id = ?1
             ORDER BY downloaded_at, rowid",
        )
        .map_err(boxed)?;
    let rows = statement
        .query_map([project.to_string()], |row| {
            Ok((
                (
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, String>(9)?,
                ),
                (
                    row.get::<_, String>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, Option<String>>(12)?,
                    row.get::<_, Option<String>>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, String>(15)?,
                    row.get::<_, i64>(16)?,
                    row.get::<_, i64>(17)?,
                    row.get::<_, i64>(18)?,
                    row.get::<_, String>(19)?,
                ),
            ))
        })
        .map_err(boxed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(boxed)?;
    rows.into_iter()
        .map(
            |(
                (id, asset, bank, result_id, page, raw_licence, title, author, author_page, code),
                (
                    stated,
                    mapped_by,
                    mapped_version,
                    mapped_value,
                    credit_line,
                    conditions,
                    found_at,
                    downloaded_at,
                    size,
                    checksum,
                ),
            )| {
                Ok(LicenceRecord {
                    id: LicenceRecordId::from(uuid(&id)?),
                    project,
                    asset: MediaAssetId::from(uuid(&asset)?),
                    bank,
                    result_id,
                    page,
                    raw_licence,
                    title,
                    author,
                    author_page,
                    licence: licence(&code).ok_or_else(|| unknown(&code))?,
                    stated: codes(&stated, licence)?,
                    mapping: match (mapped_by, mapped_version, mapped_value) {
                        (Some(description), Some(version), Some(raw_value)) => {
                            Some(LicenceMapping {
                                description,
                                version,
                                raw_value,
                            })
                        }
                        _ => None,
                    },
                    credit_line,
                    conditions: codes(&conditions, LicenceCondition::from_code)?,
                    found_at: from_unix_millis(found_at),
                    downloaded_at: from_unix_millis(downloaded_at),
                    size: u64::try_from(size).map_err(boxed)?,
                    checksum,
                })
            },
        )
        .collect()
}

fn declarations(
    conn: &Connection,
    project: VideoProjectId,
) -> Result<Vec<Declaration>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT asset_id, basis, detail, credit_line, notice, declared_at
             FROM declared_import WHERE project_id = ?1
             ORDER BY declared_at, rowid",
        )
        .map_err(boxed)?;
    let rows = statement
        .query_map([project.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(boxed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(boxed)?;
    rows.into_iter()
        .map(|(asset, basis, detail, credit_line, notice, at)| {
            let kind = BasisKind::from_code(&basis).ok_or_else(|| unknown(&basis))?;
            Ok(Declaration {
                asset: MediaAssetId::from(uuid(&asset)?),
                project,
                basis: Basis::of(kind, &detail),
                credit_line,
                notice,
                declared_at: from_unix_millis(at),
            })
        })
        .collect()
}

fn derived_links(
    conn: &Connection,
    project: VideoProjectId,
) -> Result<Vec<DerivedLink>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT clip_file, record_id FROM derived_clip WHERE project_id = ?1
             ORDER BY clip_file, record_id",
        )
        .map_err(boxed)?;
    let rows = statement
        .query_map([project.to_string()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(boxed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(boxed)?;
    rows.into_iter()
        .map(|(file, record)| {
            Ok(DerivedLink {
                project,
                file,
                record: LicenceRecordId::from(uuid(&record)?),
            })
        })
        .collect()
}

impl MediaRightsRepository for Database {
    fn media_rights(&self, project: VideoProjectId) -> Result<MediaRights, RepositoryError> {
        let conn = self.conn();
        Ok(MediaRights {
            licences: licence_records(&conn, project)?,
            declarations: declarations(&conn, project)?,
            derived: derived_links(&conn, project)?,
            on_screen: on_screen(&conn, project)?,
        })
    }

    fn save_found_asset(
        &self,
        asset: &MediaAsset,
        record: &LicenceRecord,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        insert_asset(&tx, asset)?;
        insert_record(&tx, record)?;
        tx.commit().map_err(boxed)
    }

    fn save_declared_import(
        &self,
        asset: &MediaAsset,
        declaration: &Declaration,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        insert_asset(&tx, asset)?;
        insert_declaration(&tx, declaration)?;
        tx.commit().map_err(boxed)
    }

    fn declare(&self, declaration: &Declaration) -> Result<(), RepositoryError> {
        insert_declaration(&self.conn(), declaration)
    }

    fn remove_media_asset(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM media_asset WHERE id = ?1 AND project_id = ?2",
                params![asset.to_string(), project.to_string()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn link_derived_clip(
        &self,
        project: VideoProjectId,
        file: &str,
        records: &[LicenceRecordId],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for record in records {
            insert_derived(
                &tx,
                &DerivedLink {
                    project,
                    file: file.to_owned(),
                    record: *record,
                },
            )?;
        }
        tx.commit().map_err(boxed)
    }

    fn set_credit_on_screen(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
        on: bool,
    ) -> Result<(), RepositoryError> {
        let conn = self.conn();
        if on {
            conn.execute(
                "INSERT OR IGNORE INTO credit_on_screen (asset_id, project_id)
                 SELECT id, project_id FROM media_asset WHERE id = ?1 AND project_id = ?2",
                params![asset.to_string(), project.to_string()],
            )
            .map_err(boxed)?;
        } else {
            conn.execute(
                "DELETE FROM credit_on_screen WHERE asset_id = ?1 AND project_id = ?2",
                params![asset.to_string(), project.to_string()],
            )
            .map_err(boxed)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        AssetSource, BasisKind, CcVersion, DeclarationDraft, MediaAssetRepository, MediaKind,
        PictureSize, VideoProject,
    };

    use super::*;
    use crate::media::tests::project;

    fn time(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn asset(project: &VideoProject, kind: MediaKind, source: AssetSource) -> MediaAsset {
        let id = MediaAssetId::new();
        MediaAsset {
            id,
            project: project.id,
            owner: project.owner,
            kind,
            source,
            file: MediaAsset::file_name(id, "x.jpg"),
            name: "Saturn.jpg".into(),
            duration: if kind == MediaKind::Picture {
                Duration::ZERO
            } else {
                Duration::from_secs(4)
            },
            picture: Some(PictureSize::new(4000, 3000)),
            imported_at: time(1_000),
        }
    }

    fn record(asset: &MediaAsset) -> LicenceRecord {
        let licence = LicenceCode::CcBySa(CcVersion::V3_0);
        LicenceRecord {
            id: LicenceRecordId::new(),
            project: asset.project,
            asset: asset.id,
            bank: "custom-archive".into(),
            result_id: "r-1".into(),
            page: "https://archive.example.org/r-1".into(),
            raw_licence: "by-sa 3".into(),
            title: "Saturn".into(),
            author: "Someone".into(),
            author_page: None,
            licence,
            stated: vec![licence, LicenceCode::CcBy(CcVersion::V2_0)],
            mapping: Some(LicenceMapping {
                description: "Archive".into(),
                version: "3".into(),
                raw_value: "by-sa 3".into(),
            }),
            credit_line: "Saturn, Someone".into(),
            conditions: licence.conditions(),
            found_at: time(2_000),
            downloaded_at: time(3_000),
            size: 1_234_567,
            checksum: "0123456789abcdef".repeat(4),
        }
    }

    fn declaration(asset: &MediaAsset, basis: BasisKind, detail: &str) -> Declaration {
        Declaration::new(
            asset.id,
            asset.project,
            &DeclarationDraft {
                basis,
                detail: detail.into(),
                credit_line: "© Studio".into(),
                notice: "Not endorsed by the studio.".into(),
                confirmed: true,
            },
            time(5_000),
        )
        .unwrap()
    }

    #[test]
    fn a_found_asset_and_its_record_round_trip_and_the_record_never_changes() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        let found = asset(&video, MediaKind::Picture, AssetSource::Found);
        let kept = record(&found);
        db.save_found_asset(&found, &kept).unwrap();

        assert_eq!(
            db.media_assets(video.id).unwrap(),
            std::slice::from_ref(&found)
        );
        let rights = db.media_rights(video.id).unwrap();
        assert_eq!(rights.licences, std::slice::from_ref(&kept));

        // A record is made once: saving it again fails, and so does a
        // second asset under the same record.
        let changed = LicenceRecord {
            title: "Other".into(),
            ..kept.clone()
        };
        assert!(insert_record(&db.conn(), &changed).is_err());
        let other = asset(&video, MediaKind::Video, AssetSource::Found);
        assert!(db.save_found_asset(&other, &kept).is_err());
        assert_eq!(
            db.media_assets(video.id).unwrap(),
            [found],
            "nothing half saved"
        );
        assert_eq!(db.media_rights(video.id).unwrap().licences, [kept]);
    }

    #[test]
    fn a_picture_has_no_length_and_footage_has_one() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        let mut footage = asset(&video, MediaKind::Video, AssetSource::Imported);
        footage.duration = Duration::ZERO;
        assert!(db.save_media_asset(&footage).is_err());
        let mut picture = asset(&video, MediaKind::Picture, AssetSource::Imported);
        picture.picture = None;
        assert!(
            db.save_media_asset(&picture).is_err(),
            "a picture has a size"
        );
    }

    #[test]
    fn a_declaration_is_kept_with_its_import_and_changed_in_place() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        let kit = asset(&video, MediaKind::Picture, AssetSource::Imported);
        let first = declaration(&kit, BasisKind::PressKit, "https://press.example.com");
        db.save_declared_import(&kit, &first).unwrap();
        assert_eq!(db.media_rights(video.id).unwrap().declarations, [first]);

        let again = Declaration {
            declared_at: time(9_000),
            ..declaration(&kit, BasisKind::Permission, "The studio")
        };
        db.declare(&again).unwrap();
        assert_eq!(
            db.media_rights(video.id).unwrap().declarations,
            std::slice::from_ref(&again)
        );

        // Footage imported before declares another basis later.
        let footage = asset(&video, MediaKind::Video, AssetSource::Imported);
        db.save_media_asset(&footage).unwrap();
        let own = declaration(&footage, BasisKind::MyOwn, "");
        db.declare(&own).unwrap();
        assert_eq!(db.media_rights(video.id).unwrap().declarations.len(), 2);

        // Removing the import removes its declaration; another project's
        // id removes nothing.
        db.remove_media_asset(VideoProjectId::new(), kit.id)
            .unwrap();
        assert_eq!(db.media_assets(video.id).unwrap().len(), 2);
        db.remove_media_asset(video.id, kit.id).unwrap();
        assert_eq!(db.media_rights(video.id).unwrap().declarations, [own]);
    }

    #[test]
    fn a_derived_clip_keeps_its_records_until_the_video_goes() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        let found = asset(&video, MediaKind::Picture, AssetSource::Found);
        let kept = record(&found);
        db.save_found_asset(&found, &kept).unwrap();
        db.link_derived_clip(video.id, "bridge-1.mp4", &[kept.id, kept.id])
            .unwrap();
        assert_eq!(
            db.media_rights(video.id).unwrap().derived,
            [DerivedLink {
                project: video.id,
                file: "bridge-1.mp4".into(),
                record: kept.id,
            }]
        );

        // The found asset a clip was made from cannot go while the clip
        // links to it.
        assert!(db.remove_media_asset(video.id, found.id).is_err());
        assert_eq!(db.media_rights(video.id).unwrap().licences, [kept]);

        // Deleting the video takes everything with it.
        db.conn()
            .execute(
                "DELETE FROM video_project WHERE id = ?1",
                [video.id.to_string()],
            )
            .unwrap();
        let rights = db.media_rights(video.id).unwrap();
        assert!(rights.licences.is_empty() && rights.derived.is_empty());
    }

    #[test]
    fn a_credit_shows_on_screen_only_where_turned_on() {
        let db = Database::open_in_memory().unwrap();
        let video = project(&db);
        let found = asset(&video, MediaKind::Video, AssetSource::Found);
        db.save_found_asset(&found, &record(&found)).unwrap();
        assert!(db.media_rights(video.id).unwrap().on_screen.is_empty());
        // Another project's id turns nothing on.
        db.set_credit_on_screen(VideoProjectId::new(), found.id, true)
            .unwrap();
        assert!(db.media_rights(video.id).unwrap().on_screen.is_empty());
        // Nor can a row name another project than its asset's.
        let other = project(&db);
        assert!(
            db.conn()
                .execute(
                    "INSERT INTO credit_on_screen (asset_id, project_id) VALUES (?1, ?2)",
                    params![found.id.to_string(), other.id.to_string()],
                )
                .is_err()
        );
        db.set_credit_on_screen(video.id, found.id, true).unwrap();
        db.set_credit_on_screen(video.id, found.id, true).unwrap();
        assert_eq!(db.media_rights(video.id).unwrap().on_screen, [found.id]);
        db.set_credit_on_screen(video.id, found.id, false).unwrap();
        assert!(db.media_rights(video.id).unwrap().on_screen.is_empty());
        // It goes with its asset.
        db.set_credit_on_screen(video.id, found.id, true).unwrap();
        db.conn()
            .execute(
                "DELETE FROM video_project WHERE id = ?1",
                [video.id.to_string()],
            )
            .unwrap();
        let left: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM credit_on_screen", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(left, 0);
    }
}
