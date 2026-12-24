//! Footage files (#477): the `footage_file` table, one row per footage a
//! video holds. A trigger removes the reading nothing uses any more.

use bardo_domain::{
    FootageFile, FootageRepository, MediaAsset, MediaAssetId, ProfileId, RepositoryError,
};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::media::{ASSET_COLUMNS, assets_of};
use crate::{Database, boxed};

impl FootageRepository for Database {
    fn footage_file(&self, asset: MediaAssetId) -> Result<Option<FootageFile>, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT profile_id, fingerprint, silent FROM footage_file WHERE asset_id = ?1",
                [asset.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(boxed)?
            .map(|(owner, fingerprint, silent)| {
                Ok(FootageFile {
                    asset,
                    owner: Uuid::parse_str(&owner).map_err(boxed)?.into(),
                    fingerprint,
                    silent,
                })
            })
            .transpose()
    }

    fn save_footage_file(&self, file: &FootageFile) -> Result<bool, RepositoryError> {
        let kept = self
            .conn()
            .execute(
                "INSERT INTO footage_file (asset_id, profile_id, fingerprint, silent)
                 SELECT id, profile_id, ?3, ?4 FROM media_asset
                 WHERE id = ?1 AND profile_id = ?2
                 ON CONFLICT (asset_id) DO UPDATE SET
                     fingerprint = excluded.fingerprint, silent = excluded.silent",
                params![
                    file.asset.to_string(),
                    file.owner.to_string(),
                    file.fingerprint,
                    file.silent
                ],
            )
            .map_err(boxed)?;
        Ok(kept > 0)
    }

    fn unseen_footage(&self, owner: ProfileId) -> Result<Vec<MediaAsset>, RepositoryError> {
        assets_of(
            &self.conn(),
            &format!(
                "SELECT {ASSET_COLUMNS} FROM media_asset
                 WHERE profile_id = ?1 AND kind = 'video' AND source = 'imported'
                   AND id NOT IN (SELECT asset_id FROM footage_file)
                 ORDER BY imported_at, rowid"
            ),
            &owner.to_string(),
        )
    }
}
