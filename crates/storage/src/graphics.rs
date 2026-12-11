//! Pinned graphics (#472): the copy of its graphics a video keeps once it
//! was published or exported.

use bardo_domain::{Graphics, PinnedGraphicsRepository, RepositoryError, VideoProjectId};
use rusqlite::{OptionalExtension, params};

use crate::{Database, boxed};

impl PinnedGraphicsRepository for Database {
    fn pinned_graphics(&self, video: VideoProjectId) -> Result<Option<Graphics>, RepositoryError> {
        let text: Option<String> = self
            .conn()
            .query_row(
                "SELECT graphics FROM pinned_graphics WHERE project_id = ?1",
                [video.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)?;
        Ok(text.as_deref().and_then(Graphics::from_json))
    }

    fn pin_graphics(
        &self,
        video: VideoProjectId,
        graphics: &Graphics,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO pinned_graphics (project_id, graphics) VALUES (?1, ?2)
                 ON CONFLICT (project_id) DO UPDATE SET graphics = excluded.graphics",
                params![video.to_string(), graphics.to_json()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn unpin_graphics(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM pinned_graphics WHERE project_id = ?1",
                [video.to_string()],
            )
            .map_err(boxed)?;
        Ok(())
    }
}
