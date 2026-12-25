//! The pose sheets of the world's characters (#823). Their pictures' files
//! are in the owner's `World` folder, beside the reference pictures.

use bardo_domain::{
    ChannelId, FigureMeasure, JobId, Look, Mouth, MouthFound, MouthPatch, OwnPose, PoseDrawing,
    PoseKey, PosePicture, PosePictureId, PoseSheet, PoseSheetId, PoseSheetRepository, PoseSlot,
    PoseState, Provider, RepositoryError, WorldItemId,
};
use rusqlite::{Connection, Row, Transaction, named_params, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

/// A picture's row, with the number of its sheet.
struct PictureRow {
    sheet: u32,
    id: String,
    number: u32,
    pose: String,
    mouth: Option<String>,
    state: String,
    at: i64,
    job: Option<String>,
    detail: Option<String>,
    drawing: Option<DrawingRow>,
}

struct DrawingRow {
    file: String,
    provider: String,
    model: String,
    prompt: String,
    from: Option<u32>,
    measure: FigureMeasure,
    mouth: Option<MouthFound>,
}

const SELECT_PICTURE: &str = "SELECT sheet, id, number, pose, mouth, state, at, job_id, detail,
        file, provider, model, prompt, drawn_from, width, height, head_top, head_middle,
        head_width, bottom, patch_x, patch_y, patch_width, patch_height, doubtful
    FROM pose_sheet_picture WHERE character_id = ?1 ORDER BY sheet, number";

impl PictureRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let drawing = match row.get::<_, Option<String>>("file")? {
            Some(file) => Some(DrawingRow::read(row, file)?),
            None => None,
        };
        Ok(Self {
            sheet: row.get("sheet")?,
            id: row.get("id")?,
            number: row.get("number")?,
            pose: row.get("pose")?,
            mouth: row.get("mouth")?,
            state: row.get("state")?,
            at: row.get("at")?,
            job: row.get("job_id")?,
            detail: row.get("detail")?,
            drawing,
        })
    }

    /// The picture; `None` for a pose or a mouth of a newer Bardo.
    fn into_picture(self) -> Result<Option<PosePicture>, RepositoryError> {
        let Some(pose) = PoseKey::from_code(&self.pose) else {
            return Ok(None);
        };
        let mouth = match self.mouth.as_deref() {
            None => None,
            Some(code) => match Mouth::from_code(code) {
                Some(mouth) => Some(mouth),
                None => return Ok(None),
            },
        };
        let detail = self.detail.unwrap_or_default();
        let state = match (self.drawing, self.state.as_str()) {
            (Some(drawing), "kept") => PoseState::Kept(drawing.into_drawing()?),
            (Some(drawing), _) => PoseState::Waiting(drawing.into_drawing()?),
            (None, "refused") => PoseState::Refused(detail),
            (None, _) => PoseState::Lost(detail),
        };
        Ok(Some(PosePicture {
            id: PosePictureId::from(uuid(&self.id)?),
            number: self.number,
            slot: PoseSlot { pose, mouth },
            state,
            at: from_unix_millis(self.at),
            job: self.job.as_deref().map(uuid).transpose()?.map(JobId::from),
        }))
    }
}

impl DrawingRow {
    fn read(row: &Row<'_>, file: String) -> rusqlite::Result<Self> {
        let doubtful: Option<bool> = row.get("doubtful")?;
        let patch = match row.get::<_, Option<u32>>("patch_x")? {
            Some(x) => Some(MouthPatch {
                x,
                y: row.get("patch_y")?,
                width: row.get("patch_width")?,
                height: row.get("patch_height")?,
            }),
            None => None,
        };
        Ok(Self {
            file,
            provider: row.get("provider")?,
            model: row.get("model")?,
            prompt: row.get("prompt")?,
            from: row.get("drawn_from")?,
            measure: FigureMeasure {
                width: row.get("width")?,
                height: row.get("height")?,
                head_top: row.get("head_top")?,
                head_middle: row.get("head_middle")?,
                head_width: row.get("head_width")?,
                bottom: row.get("bottom")?,
            },
            mouth: doubtful.map(|doubtful| MouthFound { patch, doubtful }),
        })
    }

    fn into_drawing(self) -> Result<PoseDrawing, RepositoryError> {
        Ok(PoseDrawing {
            file: self.file,
            provider: self.provider.parse::<Provider>().map_err(boxed)?,
            model: self.model,
            prompt: self.prompt,
            from: self.from,
            measure: self.measure,
            mouth: self.mouth,
        })
    }
}

fn state_code(state: &PoseState) -> &'static str {
    match state {
        PoseState::Kept(_) => "kept",
        PoseState::Waiting(_) => "waiting",
        PoseState::Refused(_) => "refused",
        PoseState::Lost(_) => "lost",
    }
}

fn insert_picture(
    tx: &Transaction<'_>,
    sheet: &PoseSheet,
    picture: &PosePicture,
) -> rusqlite::Result<()> {
    let drawing = picture.drawing();
    let measure = drawing.map(|drawing| drawing.measure);
    let mouth = drawing.and_then(|drawing| drawing.mouth);
    let patch = mouth.and_then(|mouth| mouth.patch);
    let detail = match &picture.state {
        PoseState::Refused(detail) | PoseState::Lost(detail) => Some(detail.as_str()),
        PoseState::Kept(_) | PoseState::Waiting(_) => None,
    };
    tx.execute(
        "INSERT INTO pose_sheet_picture (id, character_id, sheet, number, pose, mouth, state, at,
             job_id, detail, file, provider, model, prompt, drawn_from, width, height, head_top,
             head_middle, head_width, bottom, patch_x, patch_y, patch_width, patch_height,
             doubtful)
         VALUES (:id, :character, :sheet, :number, :pose, :mouth, :state, :at, :job, :detail,
             :file, :provider, :model, :prompt, :from, :width, :height, :head_top, :head_middle,
             :head_width, :bottom, :patch_x, :patch_y, :patch_width, :patch_height, :doubtful)",
        named_params! {
            ":id": picture.id.to_string(),
            ":character": sheet.character.to_string(),
            ":sheet": sheet.number,
            ":number": picture.number,
            ":pose": picture.slot.pose.code(),
            ":mouth": picture.slot.mouth.map(Mouth::code),
            ":state": state_code(&picture.state),
            ":at": to_unix_millis(picture.at),
            ":job": picture.job.map(|id| id.to_string()),
            ":detail": detail,
            ":file": drawing.map(|drawing| &drawing.file),
            ":provider": drawing.map(|drawing| drawing.provider.code()),
            ":model": drawing.map(|drawing| &drawing.model),
            ":prompt": drawing.map(|drawing| &drawing.prompt),
            ":from": drawing.and_then(|drawing| drawing.from),
            ":width": measure.map(|measure| measure.width),
            ":height": measure.map(|measure| measure.height),
            ":head_top": measure.map(|measure| measure.head_top),
            ":head_middle": measure.map(|measure| measure.head_middle),
            ":head_width": measure.map(|measure| measure.head_width),
            ":bottom": measure.map(|measure| measure.bottom),
            ":patch_x": patch.map(|patch| patch.x),
            ":patch_y": patch.map(|patch| patch.y),
            ":patch_width": patch.map(|patch| patch.width),
            ":patch_height": patch.map(|patch| patch.height),
            ":doubtful": mouth.map(|mouth| mouth.doubtful),
        },
    )?;
    Ok(())
}

fn insert_own(tx: &Transaction<'_>, sheet: &PoseSheet) -> rusqlite::Result<()> {
    for own in &sheet.own {
        tx.execute(
            "INSERT INTO pose_sheet_own (character_id, sheet, number, name, gesture)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (character_id, sheet, number) DO UPDATE SET
                 name = excluded.name, gesture = excluded.gesture",
            params![
                sheet.character.to_string(),
                sheet.number,
                own.number(),
                own.name(),
                own.gesture(),
            ],
        )?;
    }
    Ok(())
}

fn remove_pictures(tx: &Transaction<'_>, pictures: &[PosePictureId]) -> rusqlite::Result<()> {
    for id in pictures {
        tx.execute(
            "DELETE FROM pose_sheet_picture WHERE id = ?1",
            [id.to_string()],
        )?;
    }
    Ok(())
}

/// The character's sheets, with their poses and pictures, by number.
pub(crate) fn read_sheets(
    conn: &Connection,
    character: WorldItemId,
) -> Result<Vec<PoseSheet>, RepositoryError> {
    let id = character.to_string();
    let mut sheets: Vec<PoseSheet> = Vec::new();
    let rows = conn
        .prepare(
            "SELECT id, number, look, look_channel, look_notes, own_ever, created_at
                 FROM pose_sheet WHERE character_id = ?1 ORDER BY number",
        )
        .and_then(|mut statement| {
            statement
                .query_map([&id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, u32>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, u32>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(boxed)?;
    for (sheet, number, look, channel, notes, own_ever, created_at) in rows {
        let channel = channel
            .as_deref()
            .map(uuid)
            .transpose()?
            .map(ChannelId::from);
        // A look of a newer Bardo is no sheet here.
        let Some(look) = Look::from_parts(&look, channel, notes) else {
            continue;
        };
        sheets.push(PoseSheet {
            id: PoseSheetId::from(uuid(&sheet)?),
            character,
            number,
            look,
            own: Vec::new(),
            own_ever,
            created_at: from_unix_millis(created_at),
            pictures: Vec::new(),
        });
    }
    let own = conn
        .prepare(
            "SELECT sheet, number, name, gesture FROM pose_sheet_own
                 WHERE character_id = ?1 ORDER BY sheet, number",
        )
        .and_then(|mut statement| {
            statement
                .query_map([&id], |row| {
                    Ok((
                        row.get::<_, u32>(0)?,
                        OwnPose::restore(row.get(1)?, row.get(2)?, row.get(3)?),
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(boxed)?;
    for (number, own) in own {
        if let Some(sheet) = sheets.iter_mut().find(|sheet| sheet.number == number) {
            sheet.own.push(own);
        }
    }
    let pictures = conn
        .prepare(SELECT_PICTURE)
        .and_then(|mut statement| {
            statement
                .query_map([&id], PictureRow::read)?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(boxed)?;
    for row in pictures {
        let number = row.sheet;
        if let Some(sheet) = sheets.iter_mut().find(|sheet| sheet.number == number)
            && let Some(picture) = row.into_picture()?
        {
            sheet.pictures.push(picture);
        }
    }
    Ok(sheets)
}

impl PoseSheetRepository for Database {
    fn pose_sheets(&self, character: WorldItemId) -> Result<Vec<PoseSheet>, RepositoryError> {
        read_sheets(&self.conn(), character)
    }

    fn add_pose_sheet(&self, sheet: &PoseSheet) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "INSERT INTO pose_sheet (id, character_id, number, look, look_channel, look_notes,
                 own_ever, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                sheet.id.to_string(),
                sheet.character.to_string(),
                sheet.number,
                sheet.look.code(),
                sheet.look.channel().map(|id| id.to_string()),
                sheet.look.text(),
                sheet.own_ever,
                to_unix_millis(sheet.created_at),
            ],
        )
        .map_err(boxed)?;
        insert_own(&tx, sheet).map_err(boxed)?;
        for picture in &sheet.pictures {
            insert_picture(&tx, sheet, picture).map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn save_own_poses(&self, sheet: &PoseSheet) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "UPDATE pose_sheet SET own_ever = ?2 WHERE id = ?1",
            params![sheet.id.to_string(), sheet.own_ever],
        )
        .map_err(boxed)?;
        let kept = sheet
            .own
            .iter()
            .map(|own| own.number().to_string())
            .collect::<Vec<_>>()
            .join(",");
        tx.execute(
            &format!(
                "DELETE FROM pose_sheet_own
                 WHERE character_id = ?1 AND sheet = ?2 AND number NOT IN ({kept})"
            ),
            params![sheet.character.to_string(), sheet.number],
        )
        .map_err(boxed)?;
        insert_own(&tx, sheet).map_err(boxed)?;
        tx.commit().map_err(boxed)
    }

    fn save_pose_picture(
        &self,
        sheet: &PoseSheet,
        picture: &PosePicture,
    ) -> Result<Vec<String>, RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        // By what each is now, not by what `sheet` says: one that waited
        // may have been kept since.
        let replaced = tx
            .prepare(
                "DELETE FROM pose_sheet_picture
                 WHERE character_id = ?1 AND sheet = ?2 AND pose = ?3 AND mouth IS ?4
                     AND (state IN ('refused', 'lost') OR state = ?5)
                 RETURNING file",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(
                        rusqlite::params![
                            sheet.character.to_string(),
                            sheet.number,
                            picture.slot.pose.code(),
                            picture.slot.mouth.map(Mouth::code),
                            state_code(&picture.state),
                        ],
                        |row| row.get::<_, Option<String>>(0),
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        insert_picture(&tx, sheet, picture).map_err(boxed)?;
        tx.commit().map_err(boxed)?;
        Ok(replaced.into_iter().flatten().collect())
    }

    fn keep_pose_picture(
        &self,
        picture: PosePictureId,
        dropped: &[PosePictureId],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        // What it replaces goes first: a place has one kept picture.
        remove_pictures(&tx, dropped).map_err(boxed)?;
        let kept = tx
            .execute(
                "UPDATE pose_sheet_picture SET state = 'kept'
                 WHERE id = ?1 AND state = 'waiting'",
                [picture.to_string()],
            )
            .map_err(boxed)?;
        if kept == 0 {
            return Err(boxed(rusqlite::Error::QueryReturnedNoRows));
        }
        // The scenes that show the sheet follow, those of its linked
        // copies too, whose rows the mirrors changed with it.
        let sheet: String = tx
            .query_row(
                "SELECT s.id FROM pose_sheet s JOIN pose_sheet_picture p
                     ON p.character_id = s.character_id AND p.sheet = s.number
                 WHERE p.id = ?1",
                [picture.to_string()],
                |row| row.get(0),
            )
            .map_err(boxed)?;
        crate::shown_picture::link_sheet(&tx, &sheet)?;
        tx.commit().map_err(boxed)
    }

    fn remove_pose_pictures(&self, pictures: &[PosePictureId]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        remove_pictures(&tx, pictures).map_err(boxed)?;
        tx.commit().map_err(boxed)
    }

    fn remove_pose_sheet(&self, sheet: PoseSheetId) -> Result<(), RepositoryError> {
        self.conn()
            .execute("DELETE FROM pose_sheet WHERE id = ?1", [sheet.to_string()])
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "pose_sheet_tests.rs"]
mod tests;
