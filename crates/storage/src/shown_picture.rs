//! The World's pictures that composed scenes, renders and videos that went
//! out show (#825, docs/spec/posed-characters.md § *When pictures
//! change*). Whoever writes a scene links it here in the same transaction
//! ([`link_scene`]), and whoever keeps a new picture of a sheet links the
//! sheet's scenes again ([`link_sheet`]), so no path can forget to.

use std::time::SystemTime;

use bardo_domain::{
    ChannelId, Mouth, MouthPatch, PictureShown, PoseKey, PosePictureId, PoseSheetId, PoseStand,
    PosedCharacter, ProfileId, ProjectId, ReferencePictureId, RenderId, RepositoryError, SheetNow,
    ShownKind, ShownLink, ShownPart, ShownPicture, ShownPictureId, ShownPictureRepository,
    StoredComposition, VideoProjectId, WorldItemId, WorldItemUse, newly_held, pictures_shown,
};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params, params};
use uuid::Uuid;

use crate::pose_sheet::read_sheets;
use crate::{Database, boxed, to_unix_millis};

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

fn uuids<T: From<Uuid>>(text: Option<String>) -> Result<Option<T>, RepositoryError> {
    Ok(text.as_deref().map(uuid).transpose()?.map(T::from))
}

const COLUMNS: &str = "p.id, p.profile_id, p.owner_project_id, p.character_id, p.picture_id,
    p.file, p.sheet_id, p.pose, p.mouth, p.head_top, p.head_middle, p.bottom, p.photographic,
    p.of_picture_id, p.patch_x, p.patch_y, p.patch_width, p.patch_height";

struct ShownRow {
    id: String,
    owner: String,
    project: Option<String>,
    item: Option<String>,
    picture: String,
    file: String,
    sheet: Option<String>,
    pose: Option<String>,
    mouth: Option<String>,
    stand: Option<PoseStand>,
    photographic: bool,
    of: Option<String>,
    patch: Option<MouthPatch>,
}

impl ShownRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let stand = match row.get::<_, Option<i32>>("head_top")? {
            Some(head_top) => Some(PoseStand {
                head_top,
                head_middle: row.get("head_middle")?,
                bottom: row.get("bottom")?,
            }),
            None => None,
        };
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
            id: row.get("id")?,
            owner: row.get("profile_id")?,
            project: row.get("owner_project_id")?,
            item: row.get("character_id")?,
            picture: row.get("picture_id")?,
            file: row.get("file")?,
            sheet: row.get("sheet_id")?,
            pose: row.get("pose")?,
            mouth: row.get("mouth")?,
            stand,
            photographic: row
                .get::<_, Option<bool>>("photographic")?
                .unwrap_or_default(),
            of: row.get("of_picture_id")?,
            patch,
        })
    }

    /// The picture; `None` for a pose or a mouth of a newer Bardo.
    fn into_picture(self) -> Result<Option<ShownPicture>, RepositoryError> {
        let picture = uuid(&self.picture)?;
        let kind = match (self.sheet, self.pose, self.mouth) {
            (Some(sheet), Some(pose), mouth) => {
                let Some(pose) = PoseKey::from_code(&pose) else {
                    return Ok(None);
                };
                let sheet = PoseSheetId::from(uuid(&sheet)?);
                let picture = PosePictureId::from(picture);
                match (mouth, self.stand, self.of, self.patch) {
                    (Some(mouth), _, Some(of), Some(patch)) => {
                        let Some(mouth) = Mouth::from_code(&mouth) else {
                            return Ok(None);
                        };
                        ShownKind::Mouth {
                            picture,
                            sheet,
                            pose,
                            mouth,
                            of: PosePictureId::from(uuid(&of)?),
                            patch,
                        }
                    }
                    (None, Some(stand), ..) => ShownKind::Pose {
                        picture,
                        sheet,
                        pose,
                        stand,
                        photographic: self.photographic,
                    },
                    _ => return Ok(None),
                }
            }
            _ => ShownKind::Backdrop(ReferencePictureId::from(picture)),
        };
        Ok(Some(ShownPicture {
            id: ShownPictureId::from(uuid(&self.id)?),
            owner: ProfileId::from(uuid(&self.owner)?),
            project: uuids(self.project)?,
            item: uuids(self.item)?,
            file: self.file,
            kind,
        }))
    }
}

/// The shown pictures `sql` selects ([`COLUMNS`] of `p` first), in order.
fn pictures(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<ShownPicture>, RepositoryError> {
    let rows = conn
        .prepare_cached(sql)
        .and_then(|mut statement| {
            statement
                .query_map(params, ShownRow::read)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(boxed)?;
    rows.into_iter()
        .filter_map(|row| row.into_picture().transpose())
        .collect()
}

fn held(conn: &Connection, video: &str) -> Result<Vec<PictureShown>, RepositoryError> {
    let rows = conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS}, h.speaking FROM video_holds h
             JOIN shown_picture p ON p.id = h.shown_id
             WHERE h.project_id = ?1 ORDER BY p.made_at, p.id"
        ))
        .and_then(|mut statement| {
            statement
                .query_map([video], |row| {
                    Ok((ShownRow::read(row)?, row.get::<_, bool>("speaking")?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(boxed)?;
    rows.into_iter()
        .filter_map(|(row, speaking)| {
            row.into_picture()
                .map(|picture| picture.map(|picture| PictureShown { picture, speaking }))
                .transpose()
        })
        .collect()
}

/// The place's picture `id` as it is in the World now.
fn backdrop(
    conn: &Connection,
    id: ReferencePictureId,
    within: Option<&str>,
) -> Result<Option<ShownPicture>, RepositoryError> {
    let row: Option<(String, Option<String>, String, String)> = conn
        .query_row(
            "SELECT c.profile_id, c.owner_project_id, c.id, r.file FROM reference_picture r
             JOIN character c ON c.id = r.character_id
             WHERE r.id = ?1 AND (c.owner_project_id IS NULL OR c.owner_project_id = ?2)",
            params![id.to_string(), within],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(boxed)?;
    row.map(|(owner, project, item, file)| {
        Ok(ShownPicture {
            id: ShownPictureId::new(),
            owner: ProfileId::from(uuid(&owner)?),
            project: uuids(project)?,
            item: Some(WorldItemId::from(uuid(&item)?)),
            file,
            kind: ShownKind::Backdrop(id),
        })
    })
    .transpose()
}

/// What `character` shows in `video`, which keeps `held`. A picture that
/// has a record already is given as that record. Another project's is no
/// picture here: a channel that moved left them behind.
fn resolve(
    conn: &Connection,
    video: &str,
    character: &PosedCharacter,
    held: &[PictureShown],
) -> Result<Vec<PictureShown>, RepositoryError> {
    let sheet_id = character.sheet.to_string();
    let within: Option<String> = conn
        .query_row(
            "SELECT c.owner_project_id FROM video_project v
             LEFT JOIN channel c ON c.id = v.channel_id WHERE v.id = ?1",
            [video],
            |row| row.get(0),
        )
        .optional()
        .map_err(boxed)?
        .flatten();
    let known = pictures(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM shown_picture p
             WHERE (p.sheet_id = ?1 OR p.picture_id = ?2)
               AND (p.owner_project_id IS NULL OR p.owner_project_id = ?3)
             ORDER BY p.made_at DESC, p.rowid DESC"
        ),
        params![
            sheet_id,
            character.backdrop.map(|backdrop| backdrop.to_string()),
            within
        ],
    )?;
    let owner: Option<(String, String, Option<String>)> = conn
        .query_row(
            "SELECT c.id, c.profile_id, c.owner_project_id FROM pose_sheet s
             JOIN character c ON c.id = s.character_id
             WHERE s.id = ?1 AND (c.owner_project_id IS NULL OR c.owner_project_id = ?2)",
            params![sheet_id, within],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(boxed)?;
    let mut sheets = Vec::new();
    let mut whose = None;
    if let Some((item, profile, project)) = owner {
        sheets = read_sheets(conn, WorldItemId::from(uuid(&item)?))?;
        whose = Some((
            ProfileId::from(uuid(&profile)?),
            uuids::<ProjectId>(project)?,
        ));
    }
    let now = whose.and_then(|(owner, project)| {
        let sheet = sheets.iter().find(|sheet| sheet.id == character.sheet)?;
        Some(SheetNow {
            sheet,
            owner,
            project,
        })
    });
    let place = match character.backdrop {
        Some(id) => backdrop(conn, id, within.as_deref())?,
        None => None,
    };
    let mut shown = pictures_shown(character, now.as_ref(), place, held, &known);
    for shown in &mut shown {
        if let Some(record) = known.iter().find(|known| known.same(&shown.picture)) {
            shown.picture = record.clone();
        }
    }
    Ok(shown)
}

fn insert(tx: &Transaction<'_>, picture: &ShownPicture) -> rusqlite::Result<()> {
    let id = picture.id.to_string();
    let (own, sheet, pose, mouth) = match &picture.kind {
        ShownKind::Backdrop(id) => (id.to_string(), None, None, None),
        ShownKind::Pose {
            picture,
            sheet,
            pose,
            ..
        } => (picture.to_string(), Some(sheet), Some(pose), None),
        ShownKind::Mouth {
            picture,
            sheet,
            pose,
            mouth,
            ..
        } => (picture.to_string(), Some(sheet), Some(pose), Some(mouth)),
    };
    let (stand, photographic) = match &picture.kind {
        ShownKind::Pose {
            stand,
            photographic,
            ..
        } => (Some(stand), Some(*photographic)),
        _ => (None, None),
    };
    let (of, patch) = match &picture.kind {
        ShownKind::Mouth { of, patch, .. } => (Some(of.to_string()), Some(patch)),
        _ => (None, None),
    };
    tx.execute(
        "INSERT INTO shown_picture (id, profile_id, owner_project_id, character_id, picture_id,
             file, sheet_id, pose, mouth, head_top, head_middle, bottom, photographic,
             of_picture_id, patch_x, patch_y, patch_width, patch_height, made_at)
         VALUES (:id, :profile, :project, :item, :picture, :file, :sheet, :pose, :mouth,
             :head_top, :head_middle, :bottom, :photographic, :of, :x, :y, :width, :height, :at)
         ON CONFLICT (id) DO NOTHING",
        named_params! {
            ":id": id,
            ":profile": picture.owner.to_string(),
            ":project": picture.project.map(|id| id.to_string()),
            ":item": picture.item.map(|id| id.to_string()),
            ":picture": own,
            ":file": picture.file,
            ":sheet": sheet.map(|id| id.to_string()),
            ":pose": pose.map(|pose| pose.code()),
            ":mouth": mouth.map(|mouth| mouth.code()),
            ":head_top": stand.map(|stand| stand.head_top),
            ":head_middle": stand.map(|stand| stand.head_middle),
            ":bottom": stand.map(|stand| stand.bottom),
            ":photographic": photographic,
            ":of": of,
            ":x": patch.map(|patch| patch.x),
            ":y": patch.map(|patch| patch.y),
            ":width": patch.map(|patch| patch.width),
            ":height": patch.map(|patch| patch.height),
            ":at": to_unix_millis(SystemTime::now()),
        },
    )?;
    Ok(())
}

/// Links scene `position` of `plan` to what `composition` shows, whatever
/// kind the scene is now: one turned to another kind keeps its composition
/// for when it turns back, and its pictures with it.
pub(crate) fn link_scene(
    tx: &Transaction<'_>,
    video: &str,
    plan: &str,
    position: i64,
    composition: Option<&StoredComposition>,
) -> Result<(), RepositoryError> {
    tx.prepare_cached("DELETE FROM scene_shows WHERE plan_id = ?1 AND position = ?2")
        .and_then(|mut statement| statement.execute(params![plan, position]))
        .map_err(boxed)?;
    let Some(character) = composition
        .and_then(StoredComposition::composition)
        .and_then(|composition| composition.character())
    else {
        return Ok(());
    };
    let held = held(tx, video)?;
    for shown in resolve(tx, video, character, &held)? {
        insert(tx, &shown.picture).map_err(boxed)?;
        tx.execute(
            "INSERT INTO scene_shows (plan_id, position, shown_id, speaking)
             VALUES (?1, ?2, ?3, ?4)",
            params![plan, position, shown.picture.id.to_string(), shown.speaking],
        )
        .map_err(boxed)?;
    }
    Ok(())
}

/// Links again the scenes `filter` picks (of `s`, its plan `p`, with
/// `param`) that show a character.
fn link_again(tx: &Transaction<'_>, filter: &str, param: &str) -> Result<(), RepositoryError> {
    let scenes: Vec<(String, String, i64, String)> = tx
        .prepare(&format!(
            "SELECT p.project_id, s.plan_id, s.position, s.composition FROM scene s
             JOIN scene_plan p ON p.id = s.plan_id
             WHERE s.composition IS NOT NULL AND {filter}"
        ))
        .and_then(|mut statement| {
            statement
                .query_map([param], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })?
                .collect::<rusqlite::Result<_>>()
        })
        .map_err(boxed)?;
    for (video, plan, position, text) in scenes {
        let stored = StoredComposition::read(text);
        if stored
            .composition()
            .is_some_and(|composition| composition.character().is_some())
        {
            link_scene(tx, &video, &plan, position, Some(&stored))?;
        }
    }
    Ok(())
}

/// The sheets that follow sheet `?1`: those of its character's linked
/// copies. One unlinked since still says what it was copied from, and is a
/// sheet of its own.
const COPIES: &str = "SELECT f.id FROM pose_sheet f
     JOIN character c ON c.id = f.character_id
     JOIN pose_sheet o ON o.id = f.copied_from
     WHERE f.copied_from = ?1 AND c.linked_from = o.character_id";

/// Links again every scene that names the sheet, or one of its linked
/// copies: a picture of it was kept.
pub(crate) fn link_sheet(tx: &Transaction<'_>, sheet: &str) -> Result<(), RepositoryError> {
    let copies: Vec<String> = tx
        .prepare(COPIES)
        .and_then(|mut statement| {
            statement
                .query_map([sheet], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()
        })
        .map_err(boxed)?;
    for id in std::iter::once(sheet).chain(copies.iter().map(String::as_str)) {
        link_again(tx, "instr(s.composition, ?1) > 0", id)?;
    }
    Ok(())
}

/// Points what shows the linked copy `copy` of a World item at its
/// original `to`, before the copy is dropped: its scenes name the
/// original's sheets and pictures from now on, and its records stay, with
/// their files, for what went out.
pub(crate) fn repoint_copy(
    tx: &Transaction<'_>,
    copy: &str,
    to: &str,
) -> Result<(), RepositoryError> {
    let renamed: Vec<(String, String)> = tx
        .prepare(
            "SELECT id, copied_from FROM pose_sheet
             WHERE character_id = ?1 AND copied_from IS NOT NULL
             UNION ALL
             SELECT id, copied_from FROM pose_sheet_picture
             WHERE character_id = ?1 AND copied_from IS NOT NULL
             UNION ALL
             SELECT id, copied_from FROM reference_picture
             WHERE character_id = ?1 AND copied_from IS NOT NULL",
        )
        .and_then(|mut statement| {
            statement
                .query_map([copy], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()
        })
        .map_err(boxed)?;
    for (from, to) in &renamed {
        for statement in [
            "UPDATE scene SET composition = replace(composition, ?1, ?2)
             WHERE instr(composition, ?1) > 0",
            "UPDATE shown_picture SET sheet_id = ?2 WHERE sheet_id = ?1",
            "UPDATE shown_picture SET picture_id = ?2 WHERE picture_id = ?1",
            "UPDATE shown_picture SET of_picture_id = ?2 WHERE of_picture_id = ?1",
        ] {
            tx.execute(statement, params![from, to]).map_err(boxed)?;
        }
    }
    tx.execute(
        "UPDATE shown_picture SET character_id = ?2 WHERE character_id = ?1",
        params![copy, to],
    )
    .map_err(boxed)?;
    Ok(())
}

/// Once the item `id` of project `from` was made global: the records of its pictures that
/// are still in the World follow their files to the global library's
/// folder. Those of retired ones stay where their files are. Every scene
/// that names one of its sheets or pictures is linked again.
pub(crate) fn follow_global(
    tx: &Transaction<'_>,
    id: &str,
    from: &str,
) -> Result<(), RepositoryError> {
    tx.execute(
        "UPDATE shown_picture SET owner_project_id = NULL
         WHERE character_id = ?1 AND owner_project_id = ?2 AND file IN (
             SELECT file FROM pose_sheet_picture WHERE character_id = ?1 AND file IS NOT NULL
             UNION ALL
             SELECT file FROM reference_picture WHERE character_id = ?1)",
        params![id, from],
    )
    .map_err(boxed)?;
    let named: Vec<String> = tx
        .prepare(
            "SELECT id FROM pose_sheet WHERE character_id = ?1
             UNION ALL SELECT id FROM reference_picture WHERE character_id = ?1",
        )
        .and_then(|mut statement| {
            statement
                .query_map([id], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()
        })
        .map_err(boxed)?;
    for id in named {
        link_again(tx, "instr(s.composition, ?1) > 0", &id)?;
    }
    Ok(())
}

/// Lets go of what the channel's videos show of the project it leaves: a
/// scene that shows one holds the move (`channel_shows_items_of`), and what
/// is left is of files that went out and of scenes turned to another kind.
pub(crate) fn leave_behind(tx: &Transaction<'_>, channel: &str) -> rusqlite::Result<()> {
    let left = "shown_id IN (SELECT p.id FROM shown_picture p JOIN channel c ON c.id = ?1
                             WHERE p.owner_project_id = c.owner_project_id)";
    let videos = "(SELECT id FROM video_project WHERE channel_id = ?1)";
    for statement in [
        format!(
            "DELETE FROM scene_shows WHERE {left} AND plan_id IN
                 (SELECT id FROM scene_plan WHERE project_id IN {videos})"
        ),
        format!(
            "DELETE FROM render_shows WHERE {left} AND render_id IN
                 (SELECT id FROM render WHERE project_id IN {videos})"
        ),
        format!("DELETE FROM video_holds WHERE {left} AND project_id IN {videos}"),
    ] {
        tx.execute(&statement, [channel])?;
    }
    Ok(())
}

/// Links the render to what it was drawn with. A record that is gone is
/// left out.
pub(crate) fn link_render(
    tx: &Transaction<'_>,
    render: RenderId,
    shows: &[ShownLink],
) -> rusqlite::Result<()> {
    for link in shows {
        tx.execute(
            "INSERT INTO render_shows (render_id, shown_id, speaking)
             SELECT ?1, id, ?3 FROM shown_picture WHERE id = ?2
             ON CONFLICT (render_id, shown_id) DO UPDATE SET
                 speaking = max(speaking, excluded.speaking)",
            params![render.to_string(), link.picture.to_string(), link.speaking],
        )?;
    }
    Ok(())
}

fn read_link(id: String, speaking: bool) -> Result<ShownLink, RepositoryError> {
    Ok(ShownLink {
        picture: ShownPictureId::from(uuid(&id)?),
        speaking,
    })
}

/// What the render was drawn with.
pub(crate) fn render_links(
    conn: &Connection,
    render: RenderId,
) -> Result<Vec<ShownLink>, RepositoryError> {
    let rows: Vec<(String, bool)> = conn
        .prepare_cached(
            "SELECT shown_id, speaking FROM render_shows WHERE render_id = ?1 ORDER BY shown_id",
        )
        .and_then(|mut statement| {
            statement
                .query_map([render.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()
        })
        .map_err(boxed)?;
    rows.into_iter()
        .map(|(id, speaking)| read_link(id, speaking))
        .collect()
}

/// Nothing below is linked to record `p`.
const UNLINKED: &str = "NOT EXISTS (SELECT 1 FROM scene_shows l WHERE l.shown_id = p.id)
     AND NOT EXISTS (SELECT 1 FROM render_shows l WHERE l.shown_id = p.id)
     AND NOT EXISTS (SELECT 1 FROM video_holds l WHERE l.shown_id = p.id)
     AND NOT EXISTS (SELECT 1 FROM job j WHERE j.profile_id = p.profile_id
                     AND j.kind = 'render' AND j.state IN ('queued', 'running'))";

impl ShownPictureRepository for Database {
    fn character_pictures(
        &self,
        video: VideoProjectId,
        character: &PosedCharacter,
    ) -> Result<Vec<PictureShown>, RepositoryError> {
        let conn = self.conn();
        let video = video.to_string();
        let held = held(&conn, &video)?;
        resolve(&conn, &video, character, &held)
    }

    fn current_pictures(
        &self,
        video: VideoProjectId,
        character: &PosedCharacter,
    ) -> Result<Vec<PictureShown>, RepositoryError> {
        resolve(&self.conn(), &video.to_string(), character, &[])
    }

    fn scenes_show(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<(usize, ShownLink)>, RepositoryError> {
        let conn = self.conn();
        let rows: Vec<(i64, String, bool)> = conn
            .prepare_cached(
                "SELECT l.position, l.shown_id, l.speaking FROM scene_shows l
                 JOIN scene_plan p ON p.id = l.plan_id
                 JOIN scene s ON s.plan_id = l.plan_id AND s.position = l.position
                 WHERE p.project_id = ?1 AND s.kind = 'composed'
                 ORDER BY l.position, l.shown_id",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([video.to_string()], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })?
                    .collect::<rusqlite::Result<_>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(position, id, speaking)| {
                Ok((
                    usize::try_from(position).map_err(boxed)?,
                    read_link(id, speaking)?,
                ))
            })
            .collect()
    }

    fn held_pictures(&self, video: VideoProjectId) -> Result<Vec<PictureShown>, RepositoryError> {
        held(&self.conn(), &video.to_string())
    }

    fn hold_pictures(
        &self,
        video: VideoProjectId,
        shown: &[ShownLink],
    ) -> Result<(), RepositoryError> {
        let id = video.to_string();
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let mut out = Vec::new();
        for link in shown {
            out.extend(
                pictures(
                    &tx,
                    &format!("SELECT {COLUMNS} FROM shown_picture p WHERE p.id = ?1"),
                    [link.picture.to_string()],
                )?
                .into_iter()
                .map(|picture| PictureShown {
                    picture,
                    speaking: link.speaking,
                }),
            );
        }
        let added = newly_held(&held(&tx, &id)?, &out);
        if added.is_empty() {
            return Ok(());
        }
        for shown in &added {
            tx.execute(
                "INSERT INTO video_holds (project_id, shown_id, speaking) VALUES (?1, ?2, ?3)
                 ON CONFLICT (project_id, shown_id) DO UPDATE SET speaking = excluded.speaking",
                params![id, shown.picture.id.to_string(), shown.speaking],
            )
            .map_err(boxed)?;
        }
        link_again(&tx, "p.project_id = ?1", &id)?;
        tx.commit().map_err(boxed)
    }

    fn let_pictures_go(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        let id = video.to_string();
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute("DELETE FROM video_holds WHERE project_id = ?1", [&id])
            .map_err(boxed)?;
        link_again(&tx, "p.project_id = ?1", &id)?;
        tx.commit().map_err(boxed)
    }

    fn videos_showing(&self, part: ShownPart) -> Result<Vec<WorldItemUse>, RepositoryError> {
        let sheets = format!("p.sheet_id IN (SELECT ?1 UNION ALL {COPIES})");
        let (filter, id, pose, mouth) = match part {
            ShownPart::Item(item) => (
                "p.character_id = ?1".to_owned(),
                item.to_string(),
                None,
                None,
            ),
            ShownPart::Sheet(sheet) => (sheets, sheet.to_string(), None, None),
            ShownPart::Pose(sheet, pose) => (
                format!("{sheets} AND p.pose = ?2"),
                sheet.to_string(),
                Some(pose.code()),
                None,
            ),
            ShownPart::Mouth(sheet, pose, mouth) => (
                format!("{sheets} AND p.pose = ?2 AND p.mouth = ?3"),
                sheet.to_string(),
                Some(pose.code()),
                Some(mouth.code()),
            ),
        };
        let conn = self.conn();
        // Every parameter is named in each query, used or not.
        let rows: Vec<(String, String, bool)> = conn
            .prepare(&format!(
                "SELECT DISTINCT v.id, v.title, v.archived_at IS NOT NULL
                 FROM shown_picture p
                 JOIN scene_shows l ON l.shown_id = p.id
                 JOIN scene s ON s.plan_id = l.plan_id AND s.position = l.position
                 JOIN scene_plan sp ON sp.id = l.plan_id
                 JOIN video_project v ON v.id = sp.project_id
                 WHERE s.kind = 'composed' AND {filter}
                   AND (?2 IS NULL OR 1) AND (?3 IS NULL OR 1)
                 ORDER BY v.title COLLATE NOCASE, v.id"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map(params![id, pose, mouth], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })?
                    .collect::<rusqlite::Result<_>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(video, title, archived)| {
                Ok(WorldItemUse {
                    video: VideoProjectId::from(uuid(&video)?),
                    title,
                    archived,
                })
            })
            .collect()
    }

    fn channel_shows_items_of(
        &self,
        channel: ChannelId,
        project: ProjectId,
    ) -> Result<bool, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM video_project v
                     JOIN scene_plan sp ON sp.project_id = v.id
                     JOIN scene_shows l ON l.plan_id = sp.id
                     JOIN scene s ON s.plan_id = l.plan_id AND s.position = l.position
                     JOIN shown_picture p ON p.id = l.shown_id
                     WHERE v.channel_id = ?1 AND s.kind = 'composed'
                       AND p.owner_project_id = ?2)",
                params![channel.to_string(), project.to_string()],
                |row| row.get(0),
            )
            .map_err(boxed)
    }

    fn is_shown_file(
        &self,
        project: Option<ProjectId>,
        file: &str,
    ) -> Result<bool, RepositoryError> {
        is_shown(&self.conn(), project, file).map_err(boxed)
    }

    fn unlinked_pictures(&self, owner: ProfileId) -> Result<Vec<ShownPicture>, RepositoryError> {
        pictures(
            &self.conn(),
            &format!(
                "SELECT {COLUMNS} FROM shown_picture p WHERE p.profile_id = ?1 AND {UNLINKED}"
            ),
            [owner.to_string()],
        )
    }

    fn forget_shown(&self, picture: &ShownPicture) -> Result<bool, RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let gone = tx
            .execute(
                &format!("DELETE FROM shown_picture AS p WHERE p.id = ?1 AND {UNLINKED}"),
                [picture.id.to_string()],
            )
            .map_err(boxed)?;
        // Its file may still be the World's, or another record's.
        let project = picture.project.map(|id| id.to_string());
        let used = is_shown(&tx, picture.project, &picture.file).map_err(boxed)?
            || tx
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM pose_sheet_picture f
                                    JOIN character c ON c.id = f.character_id
                                    WHERE f.file = ?1 AND c.owner_project_id IS ?2)
                         OR EXISTS (SELECT 1 FROM reference_picture f
                                    JOIN character c ON c.id = f.character_id
                                    WHERE f.file = ?1 AND c.owner_project_id IS ?2)",
                    params![picture.file, project],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(boxed)?;
        tx.commit().map_err(boxed)?;
        Ok(gone > 0 && !used)
    }
}

fn is_shown(conn: &Connection, project: Option<ProjectId>, file: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM shown_picture
                        WHERE owner_project_id IS ?1 AND file = ?2)",
        params![project.map(|id| id.to_string()), file],
        |row| row.get(0),
    )
}

#[cfg(test)]
#[path = "shown_picture_tests.rs"]
mod tests;
