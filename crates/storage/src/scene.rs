use std::time::Duration;

use bardo_domain::{
    AspectRatio, BackdropId, CastMember, CastRecord, ClipDraftOf, ClipModelRef, ClipReferenceJob,
    ComposedClip, ComposedMarks, ComposedShot, DraftFinal, DrawnReference, FoundShot, FrameSource,
    GenerationId, JobFailureKind, JobId, MediaAssetId, NarrationId, Place, PlaceRecord,
    PortraitsUsed, ProductChecks, ProductImageId, ProductLayout, ProfileId, Provider,
    RepositoryError, Scene, SceneCamera, SceneClip, SceneGuide, SceneImage, SceneKind, ScenePlan,
    ScenePlanId, ScenePlanRecord, ScenePlanRepository, ScenePrompt, SceneRecord,
    ShotBackdropDrawing, ShotColor, ShotLook, StoredComposition, StoredCustomScene,
    StoredThreeDScene, StretchLimit, VideoProjectId, WorldItemId,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::channel::clip_model;
use crate::script::{generation, insert_generation};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

#[derive(Debug, thiserror::Error)]
#[error("stored scene plan is invalid: {0}")]
struct InvalidRow(String);

fn invalid(detail: impl Into<String>) -> RepositoryError {
    boxed(InvalidRow(detail.into()))
}

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn duration(millis: i64) -> Result<Duration, RepositoryError> {
    u64::try_from(millis)
        .map(Duration::from_millis)
        .map_err(boxed)
}

fn prompt(text: &str) -> Result<ScenePrompt, RepositoryError> {
    ScenePrompt::new(text).map_err(|error| invalid(format!("{error:?}")))
}

/// A scene row as stored, before domain validation.
struct SceneRow {
    start_ms: i64,
    end_ms: i64,
    text: String,
    generated_prompt: String,
    prompt: String,
    image: (Option<String>, Option<String>),
    pending: (Option<String>, Option<String>),
    failure: Option<String>,
    motion_prompt: Option<String>,
    clip_model: (Option<String>, Option<String>),
    clip_failure: Option<String>,
    cast_members: String,
    planned_motion: Option<String>,
    place: Option<i64>,
    image_portraits: Option<String>,
    pending_portraits: Option<String>,
    kind: String,
    product_image: Option<String>,
    /// The composed picture's file, product image and frame shape.
    shot: (Option<String>, Option<String>, Option<String>),
    /// The look chosen for its product shot, and the look and tones of
    /// its composed picture.
    look: Option<String>,
    shot_look: Option<String>,
    shot_tones: Option<String>,
    /// What it holds about the product in use (#279).
    product_checks: Option<String>,
    /// The end card design it shows, and the one its picture shows (#281).
    card: Option<String>,
    shot_card: Option<String>,
    /// The layout its composed picture sets its image in (#320).
    shot_layout: Option<String>,
    objects: String,
    /// The found asset it shows (#444), with the asset's file, kind and
    /// length as the project holds them (none when it is gone), the in
    /// point and the stretch limit.
    found: Option<String>,
    found_media: (Option<String>, Option<String>, Option<i64>),
    found_in_point_ns: i64,
    found_stretch: Option<i64>,
    matches_neighbour: bool,
    follows_on: bool,
    ends_on_image: bool,
    extends_before: bool,
    continues: bool,
    reconstruction: bool,
    /// Its composition as stored (#472), and the composed clip's file,
    /// fingerprint, frame shape and length.
    composition: Option<String>,
    composed: (Option<String>, Option<String>, Option<String>, Option<i64>),
    /// What a version's copy of its composition asks to look at (#473).
    composed_marks: i64,
    /// Whether it is the scene planner's own (#474).
    composition_proposed: bool,
    /// Its camera (#605): position, lens, move and what the viewer learns.
    camera: [String; 4],
    /// The pictures its image and the image waiting were drawn with.
    references: (String, String),
    /// Its motion guide (#625), as JSON; empty for none.
    motion_guide: String,
    custom: Option<String>,
    three_d: Option<String>,
}

/// The clip Bardo made for a composed scene, from its four columns; none
/// unless all are there and read.
fn composed_clip(
    (file, fingerprint, aspect, length): (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
    ),
) -> Option<ComposedClip> {
    Some(ComposedClip {
        file: file?,
        fingerprint: fingerprint?,
        aspect: aspect?.parse().ok()?,
        length: Duration::from_nanos(u64::try_from(length?).ok()?),
    })
}

fn composed_length_ns(scene: &Scene) -> Result<Option<i64>, RepositoryError> {
    scene
        .composed_clip()
        .map(|clip| i64::try_from(clip.length.as_nanos()).map_err(boxed))
        .transpose()
}

/// What a found scene shows, from its stored asset and the asset's own
/// row; `None` when the asset is gone or will not read.
fn found_shot(row: &SceneRow) -> Option<FoundShot> {
    let asset = MediaAssetId::from(Uuid::parse_str(row.found.as_deref()?).ok()?);
    let (Some(file), Some(kind), Some(length)) = &row.found_media else {
        return None;
    };
    let shot = match kind.as_str() {
        "picture" => FoundShot::picture(asset, file.clone()),
        "video" => FoundShot::footage(
            asset,
            file.clone(),
            Duration::from_nanos(u64::try_from(*length).ok().filter(|ns| *ns > 0)?),
            row.found_stretch
                .and_then(|percent| u32::try_from(percent).ok())
                .map(StretchLimit::new),
        ),
        _ => return None,
    };
    let in_point = Duration::from_nanos(u64::try_from(row.found_in_point_ns).unwrap_or(0));
    Some(shot.with_in_point(in_point))
}

/// The stretch limit a found scene's footage was placed under, as stored.
fn found_stretch_code(scene: &Scene) -> Option<i64> {
    scene
        .found()
        .and_then(|found| found.stretch)
        .map(|limit| i64::from(limit.percent()))
}

fn found_in_point_ns(scene: &Scene) -> Result<i64, RepositoryError> {
    i64::try_from(scene.found().map_or(0, |found| found.in_point.as_nanos())).map_err(boxed)
}

/// What a scene holds about the product in use (#279) as stored; none
/// when it holds nothing.
fn product_checks_code(scene: &Scene) -> Option<String> {
    let checks = scene.product_checks();
    (checks != ProductChecks::default()).then(|| {
        let id = |id: Option<GenerationId>| id.map_or_else(|| "-".to_owned(), |id| id.to_string());
        format!(
            "{},{},{},{}",
            u8::from(checks.image_drawn),
            u8::from(checks.pending_drawn),
            id(checks.picture),
            id(checks.clip)
        )
    })
}

/// [`product_checks_code`] read back. A line that will not read holds
/// nothing: the scene is drawn and checked again.
fn parse_product_checks(code: Option<&str>) -> ProductChecks {
    let Some(code) = code else {
        return ProductChecks::default();
    };
    let parts: Vec<&str> = code.split(',').collect();
    let id = |part: &str| {
        (part != "-")
            .then(|| Uuid::parse_str(part).ok().map(GenerationId::from))
            .flatten()
    };
    match parts.as_slice() {
        [image, pending, picture, clip] => ProductChecks {
            image_drawn: *image == "1",
            pending_drawn: *pending == "1",
            picture: id(picture),
            clip: id(clip),
        },
        _ => ProductChecks::default(),
    }
}

/// The picture composed for a scene, as stored: its three columns are set
/// together.
fn composed_shot(
    (file, image, aspect): (Option<String>, Option<String>, Option<String>),
    look: Option<&str>,
    tones: Option<&str>,
    card: Option<String>,
    layout: Option<&str>,
) -> Result<Option<ComposedShot>, RepositoryError> {
    match (file, image, aspect) {
        // An end card's picture may show no image (#281); every other
        // shows one.
        (Some(file), image, Some(aspect)) if image.is_some() || card.is_some() => {
            Ok(Some(ComposedShot {
                file,
                image: image
                    .as_deref()
                    .map(uuid)
                    .transpose()?
                    .map(ProductImageId::from),
                card,
                aspect: aspect.parse::<AspectRatio>().map_err(boxed)?,
                // A look that will not read is no look: the picture is
                // composed again, for free.
                look: look.and_then(ShotLook::from_code),
                // A layout that will not read is none, likewise.
                layout: layout.and_then(ProductLayout::from_code),
                tones: tones.map(ShotColor::list_from_code).unwrap_or_default(),
            }))
        }
        // Half a composed picture is no picture: the scene waits to be
        // composed again, for free, and the rest of the plan still loads.
        _ => Ok(None),
    }
}

/// The look chosen for a scene's product shot as stored: none for the
/// first look.
fn look_code(scene: &Scene) -> Option<String> {
    (scene.look() != ShotLook::default()).then(|| scene.look().code())
}

fn shot_look_code(scene: &Scene) -> Option<String> {
    scene
        .shot()
        .and_then(|shot| shot.look)
        .map(|look| look.code())
}

fn shot_layout_code(scene: &Scene) -> Option<&'static str> {
    scene
        .shot()
        .and_then(|shot| shot.layout)
        .map(ProductLayout::code)
}

fn shot_tones_code(scene: &Scene) -> Option<String> {
    scene
        .shot()
        .filter(|shot| !shot.tones.is_empty())
        .map(|shot| ShotColor::list_code(&shot.tones))
}

/// A scene's cast members as stored: positions separated by commas.
fn cast_members(scene: &Scene) -> String {
    scene
        .cast()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_cast_members(text: &str) -> Result<Vec<usize>, RepositoryError> {
    text.split(',')
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse::<usize>()
                .map_err(|_| invalid(format!("cast member {part}")))
        })
        .collect()
}

/// The portraits an image was drawn with, as the `scene` table keeps them.
fn portraits_used(portraits: Option<&PortraitsUsed>) -> Option<String> {
    portraits.map(|portraits| {
        portraits
            .iter()
            .map(|(member, portrait)| match portrait {
                Some(id) => format!("{member}:{id}"),
                None => format!("{member}:-"),
            })
            .collect::<Vec<_>>()
            .join(",")
    })
}

/// Reads what [`portraits_used`] wrote. A value that does not read is
/// taken as not recorded, like an image from before the record: the plan
/// still loads, and the image is told by the portraits there are now.
fn parse_portraits_used(text: Option<&str>) -> Option<PortraitsUsed> {
    text?
        .split(',')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (member, portrait) = part.split_once(':')?;
            let portrait = match portrait {
                "-" => None,
                id => Some(GenerationId::from(uuid(id).ok()?)),
            };
            Some((member.parse::<usize>().ok()?, portrait))
        })
        .collect()
}

fn failure_kind(code: Option<String>) -> Result<Option<JobFailureKind>, RepositoryError> {
    code.map(|code| code.parse::<JobFailureKind>())
        .transpose()
        .map_err(boxed)
}

/// Clip slots: the clip the cut uses, and a new one waiting for review.
const CURRENT: &str = "current";
const PENDING: &str = "pending";

/// The scene's clip in `slot`, if it has one.
fn clip(
    conn: &Connection,
    plan: &str,
    position: i64,
    slot: &str,
) -> Result<Option<SceneClip>, RepositoryError> {
    let row = conn
        .query_row(
            "SELECT file, seconds, source_image_id, generation_id, stretch_percent,
                 follows_file, follows_at_ns, draft_handle, draft_model, draft_final
             FROM scene_clip
             WHERE plan_id = ?1 AND position = ?2 AND slot = ?3",
            params![plan, position, slot],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, u32>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    (
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                    ),
                ))
            },
        )
        .optional()
        .map_err(boxed)?;
    let Some((file, seconds, source, generation_id, stretch, follows_file, follows_at, draft)) =
        row
    else {
        return Ok(None);
    };
    Ok(Some(SceneClip {
        draft: clip_draft(draft),
        follows: follows(follows_file, follows_at)?,
        file,
        seconds: u32::try_from(seconds).map_err(boxed)?,
        stretch: (stretch > 0).then(|| StretchLimit::new(stretch)),
        source_image: GenerationId::from(uuid(&source)?),
        generation: generation(conn, &generation_id)?,
    }))
}

/// The frame a follow-on clip started from (#446), as stored.
fn follows(file: Option<String>, at: Option<i64>) -> Result<Option<FrameSource>, RepositoryError> {
    Ok(match (file, at) {
        (None, _) => None,
        (Some(file), None) => Some(FrameSource::Still { file }),
        (Some(file), Some(at)) => Some(FrameSource::Video {
            file,
            at: Duration::from_nanos(u64::try_from(at).map_err(boxed)?),
        }),
    })
}

/// A follow-on's frame as stored: its file, and where in it for a video.
fn follows_columns(clip: &SceneClip) -> Result<(Option<&str>, Option<i64>), RepositoryError> {
    Ok(match &clip.follows {
        None => (None, None),
        Some(FrameSource::Still { file }) => (Some(file.as_str()), None),
        Some(FrameSource::Video { file, at }) => (
            Some(file.as_str()),
            Some(i64::try_from(at.as_nanos()).map_err(boxed)?),
        ),
    })
}

fn image(
    conn: &Connection,
    (file, generation_id): (Option<String>, Option<String>),
) -> Result<Option<SceneImage>, RepositoryError> {
    match (file, generation_id) {
        (Some(file), Some(id)) => Ok(Some(SceneImage {
            file,
            generation: generation(conn, &id)?,
        })),
        (None, None) => Ok(None),
        _ => Err(invalid("an image without its file or generation")),
    }
}

impl SceneRow {
    fn into_scene(
        self,
        conn: &Connection,
        plan: &str,
        position: i64,
    ) -> Result<Scene, RepositoryError> {
        let found = found_shot(&self);
        Ok(Scene::restore(SceneRecord {
            start: duration(self.start_ms)?,
            end: duration(self.end_ms)?,
            text: self.text,
            generated_prompt: prompt(&self.generated_prompt)?,
            prompt: prompt(&self.prompt)?,
            image: image(conn, self.image)?,
            pending: image(conn, self.pending)?,
            failure: failure_kind(self.failure)?,
            motion_prompt: self.motion_prompt.as_deref().map(prompt).transpose()?,
            clip_model: clip_model(self.clip_model)?,
            clip: clip(conn, plan, position, CURRENT)?,
            pending_clip: clip(conn, plan, position, PENDING)?,
            clip_failure: failure_kind(self.clip_failure)?,
        })
        .with_cast(parse_cast_members(&self.cast_members)?)
        .with_planned_motion(self.planned_motion.as_deref().map(prompt).transpose()?)
        .with_place(self.place.map(usize::try_from).transpose().map_err(boxed)?)
        .with_portraits(
            parse_portraits_used(self.image_portraits.as_deref()),
            parse_portraits_used(self.pending_portraits.as_deref()),
        )
        // A kind this version does not know is a drawn scene.
        .with_kind(
            SceneKind::from_code(&self.kind).unwrap_or_default(),
            self.product_image
                .as_deref()
                .map(uuid)
                .transpose()?
                .map(ProductImageId::from),
            composed_shot(
                self.shot,
                self.shot_look.as_deref(),
                self.shot_tones.as_deref(),
                self.shot_card,
                self.shot_layout.as_deref(),
            )?,
        )
        .with_card(self.card)
        // A look that will not read is the first look.
        .with_look(
            self.look
                .as_deref()
                .and_then(ShotLook::from_code)
                .unwrap_or_default(),
        )
        .with_product_checks(parse_product_checks(self.product_checks.as_deref()))
        .with_objects(parse_objects(&self.objects))
        // A found scene whose asset is gone reads as a drawn one (#444).
        .with_found(found)
        .with_found_marks(self.matches_neighbour, self.reconstruction)
        .with_follow_on(self.follows_on, self.ends_on_image, self.continues)
        .with_extends_before(self.extends_before)
        // Kept as stored, whatever it holds: a composition of a newer Bardo
        // is never rewritten here (#472).
        .with_composition(
            self.composition.map(StoredComposition::read),
            composed_clip(self.composed),
        )
        .with_composed_marks(ComposedMarks::from_bits(self.composed_marks))
        .with_composition_proposed(self.composition_proposed)
        .with_camera(SceneCamera::new(
            &self.camera[0],
            &self.camera[1],
            &self.camera[2],
            &self.camera[3],
        ))
        .with_drawn_references(
            parse_drawn_references(&self.references.0),
            parse_drawn_references(&self.references.1),
        )
        .with_motion_guide(SceneGuide::from_code(&self.motion_guide))
        // A newer Bardo's is never rewritten here either (#741).
        .with_custom(self.custom.map(StoredCustomScene::read))
        // Nor what it keeps as a 3D scene (#735).
        .with_three_d(self.three_d.map(StoredThreeDScene::read)))
    }
}

/// A scene's motion guide as stored (#625): empty for none.
fn motion_guide_code(scene: &Scene) -> String {
    scene
        .motion_guide()
        .map(SceneGuide::to_code)
        .unwrap_or_default()
}

fn scenes(conn: &Connection, plan: &str) -> Result<Vec<Scene>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT s.start_ms, s.end_ms, s.text, s.generated_prompt, s.prompt, s.image_file,
                 s.image_generation_id, s.pending_file, s.pending_generation_id, s.failure,
                 s.motion_prompt, s.clip_provider, s.clip_model, s.clip_failure, s.position,
                 s.cast_members, s.planned_motion_prompt, s.place, s.image_portraits,
                 s.pending_portraits, s.kind, s.product_image_id, s.shot_file,
                 s.shot_image_id, s.shot_aspect, s.look, s.shot_look, s.shot_tones,
                 s.product_checks, s.card, s.shot_card, s.objects, s.found_asset_id, m.file,
                 m.kind, m.duration_ns, s.found_in_point_ns, s.found_stretch_percent,
                 s.matches_neighbour, s.reconstruction, s.follows_on, s.ends_on_image,
                 s.continues, s.composition, s.composed_file, s.composed_fingerprint,
                 s.composed_aspect, s.composed_length_ns, s.composed_marks,
                 s.camera_position, s.camera_lens, s.camera_move, s.camera_learns,
                 s.image_references, s.pending_references, s.motion_guide, s.shot_layout,
                 s.extends_before, s.composition_proposed, s.custom, s.three_d
             FROM scene s
             JOIN scene_plan p ON p.id = s.plan_id
             LEFT JOIN media_asset m
                 ON m.id = s.found_asset_id AND m.project_id = p.project_id
             WHERE s.plan_id = ?1 ORDER BY s.position",
        )
        .map_err(boxed)?;
    let rows = statement
        .query_map([plan], |row| {
            Ok((
                SceneRow {
                    start_ms: row.get(0)?,
                    end_ms: row.get(1)?,
                    text: row.get(2)?,
                    generated_prompt: row.get(3)?,
                    prompt: row.get(4)?,
                    image: (row.get(5)?, row.get(6)?),
                    pending: (row.get(7)?, row.get(8)?),
                    failure: row.get(9)?,
                    motion_prompt: row.get(10)?,
                    clip_model: (row.get(11)?, row.get(12)?),
                    clip_failure: row.get(13)?,
                    cast_members: row.get(15)?,
                    planned_motion: row.get(16)?,
                    place: row.get(17)?,
                    image_portraits: row.get(18)?,
                    pending_portraits: row.get(19)?,
                    kind: row.get(20)?,
                    product_image: row.get(21)?,
                    shot: (row.get(22)?, row.get(23)?, row.get(24)?),
                    look: row.get(25)?,
                    shot_look: row.get(26)?,
                    shot_tones: row.get(27)?,
                    product_checks: row.get(28)?,
                    card: row.get(29)?,
                    shot_card: row.get(30)?,
                    shot_layout: row.get(56)?,
                    objects: row.get(31)?,
                    found: row.get(32)?,
                    found_media: (row.get(33)?, row.get(34)?, row.get(35)?),
                    found_in_point_ns: row.get(36)?,
                    found_stretch: row.get(37)?,
                    matches_neighbour: row.get(38)?,
                    reconstruction: row.get(39)?,
                    follows_on: row.get(40)?,
                    ends_on_image: row.get(41)?,
                    extends_before: row.get(57)?,
                    continues: row.get(42)?,
                    composition: row.get(43)?,
                    composed: (row.get(44)?, row.get(45)?, row.get(46)?, row.get(47)?),
                    composed_marks: row.get(48)?,
                    composition_proposed: row.get(58)?,
                    camera: [row.get(49)?, row.get(50)?, row.get(51)?, row.get(52)?],
                    references: (row.get(53)?, row.get(54)?),
                    motion_guide: row.get(55)?,
                    custom: row.get(59)?,
                    three_d: row.get(60)?,
                },
                row.get::<_, i64>(14)?,
            ))
        })
        .map_err(boxed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(boxed)?;
    rows.into_iter()
        .map(|(row, position)| row.into_scene(conn, plan, position))
        .collect()
}

/// The plan's cast, in order.
fn cast(conn: &Connection, plan: &str) -> Result<Vec<CastMember>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT name, generated_description, description, portrait_file,
                 portrait_generation_id, failure, described_only, character_id, kind,
                 sheet_file, sheet_generation_id, sheet_portrait_generation_id
             FROM scene_cast WHERE plan_id = ?1 ORDER BY position",
        )
        .map_err(boxed)?;
    #[allow(clippy::type_complexity)]
    let rows: Vec<(
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
        Option<String>,
        String,
        (Option<String>, Option<String>, Option<String>),
    )> = statement
        .query_map([plan], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                (row.get(9)?, row.get(10)?, row.get(11)?),
            ))
        })
        .map_err(boxed)?
        .collect::<Result<_, _>>()
        .map_err(boxed)?;
    rows.into_iter()
        .map(
            |(
                name,
                generated,
                description,
                file,
                generation_id,
                failure,
                described_only,
                character,
                kind,
                (sheet_file, sheet_generation, sheet_of),
            )| {
                // The column's check allows no other value.
                let kind = bardo_domain::CastKind::from_code(&kind).unwrap_or_default();
                // A sheet whose portrait does not read is no sheet: it is
                // never sent for a portrait it may not be of.
                let sheet = sheet_of
                    .and_then(|of| uuid::Uuid::parse_str(&of).ok())
                    .map(bardo_domain::GenerationId::from)
                    .map(|of| {
                        Ok::<_, RepositoryError>(
                            image(conn, (sheet_file, sheet_generation))?
                                .map(|image| bardo_domain::CastSheet { image, of }),
                        )
                    })
                    .transpose()?
                    .flatten();
                Ok(CastMember::restore(CastRecord {
                    name,
                    generated_description: prompt(&generated)?,
                    description: prompt(&description)?,
                    portrait: image(conn, (file, generation_id))?,
                    failure: failure_kind(failure)?,
                })
                .with_described_only(described_only)
                .with_kind(kind)
                .with_sheet(sheet)
                // A value that does not read is no link: the member stays
                // the video's own.
                .with_character(
                    character
                        .and_then(|id| uuid::Uuid::parse_str(&id).ok())
                        .map(bardo_domain::WorldItemId::from),
                ))
            },
        )
        .collect()
}

/// Writes cast member `index` in place of the saved one, with its
/// portrait's generation.
fn write_cast_member(
    tx: &Transaction<'_>,
    plan: &str,
    index: usize,
    member: &CastMember,
) -> Result<(), RepositoryError> {
    if let Some(portrait) = member.portrait() {
        insert_generation(tx, &portrait.generation)?;
    }
    let sheet = member.stored_sheet();
    if let Some(sheet) = sheet {
        insert_generation(tx, &sheet.image.generation)?;
    }
    tx.execute(
        "INSERT INTO scene_cast (plan_id, position, name, generated_description, description,
             portrait_file, portrait_generation_id, failure, described_only, character_id,
             kind, sheet_file, sheet_generation_id, sheet_portrait_generation_id)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
             -- A character deleted meanwhile is no link.
             (SELECT id FROM character WHERE id = ?10), ?11, ?12, ?13, ?14
         WHERE 1
         ON CONFLICT (plan_id, position) DO UPDATE SET
             description = excluded.description,
             portrait_file = excluded.portrait_file,
             portrait_generation_id = excluded.portrait_generation_id,
             failure = excluded.failure,
             described_only = excluded.described_only,
             character_id = excluded.character_id,
             kind = excluded.kind,
             sheet_file = excluded.sheet_file,
             sheet_generation_id = excluded.sheet_generation_id,
             sheet_portrait_generation_id = excluded.sheet_portrait_generation_id",
        params![
            plan,
            position(index)?,
            member.name,
            member.generated_description().as_str(),
            member.description().as_str(),
            member.portrait().map(|portrait| portrait.file.as_str()),
            member
                .portrait()
                .map(|portrait| portrait.generation.id.to_string()),
            member.failure().map(|kind| kind.code()),
            member.is_described_only(),
            member.character().map(|id| id.to_string()),
            member.kind().code(),
            sheet.map(|sheet| sheet.image.file.as_str()),
            sheet.map(|sheet| sheet.image.generation.id.to_string()),
            sheet.map(|sheet| sheet.of.to_string()),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

/// The pictures an image was drawn with, as stored (#605): one a line, as
/// job, file and name separated by tabs.
fn drawn_references_code(references: &[DrawnReference]) -> String {
    let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
    references
        .iter()
        .map(|reference| {
            format!(
                "{}\t{}\t{}",
                reference.job.code(),
                clean(&reference.file),
                clean(&reference.name)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Reads what [`drawn_references_code`] wrote; a line that does not read
/// (a job this version does not know) is left out: the clip goes without
/// that reference.
fn parse_drawn_references(code: &str) -> Vec<DrawnReference> {
    code.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let job = ClipReferenceJob::from_code(parts.next()?)?;
            let file = parts.next().filter(|file| !file.is_empty())?.to_owned();
            let name = parts.next().unwrap_or_default().to_owned();
            Some(DrawnReference { job, name, file })
        })
        .collect()
}

/// The world objects a scene shows, as stored: ids, comma separated.
fn objects_code(objects: &[WorldItemId]) -> String {
    objects
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The world objects stored as `code`; an id that does not read is left
/// out.
fn parse_objects(code: &str) -> Vec<WorldItemId> {
    code.split(',')
        .filter_map(|id| uuid::Uuid::parse_str(id.trim()).ok())
        .map(WorldItemId::from)
        .collect()
}

/// The plan's places, in order.
fn places(conn: &Connection, plan: &str) -> Result<Vec<Place>, RepositoryError> {
    let mut statement = conn
        .prepare(
            "SELECT name, generated_description, description, item_id
             FROM scene_place WHERE plan_id = ?1 ORDER BY position",
        )
        .map_err(boxed)?;
    let rows: Vec<(String, String, String, Option<String>)> = statement
        .query_map([plan], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(boxed)?
        .collect::<Result<_, _>>()
        .map_err(boxed)?;
    rows.into_iter()
        .map(|(name, generated, description, item)| {
            Ok(Place::restore(PlaceRecord {
                name,
                generated_description: prompt(&generated)?,
                description: prompt(&description)?,
            })
            .with_item(
                item.as_deref()
                    .and_then(|id| uuid::Uuid::parse_str(id).ok())
                    .map(WorldItemId::from),
            ))
        })
        .collect()
}

/// Writes place `index` in place of the saved one: only its description
/// and the world place it follows change after the plan is made.
fn write_place(
    tx: &Transaction<'_>,
    plan: &str,
    index: usize,
    place: &Place,
) -> Result<(), RepositoryError> {
    tx.execute(
        "INSERT INTO scene_place (plan_id, position, name, generated_description, description,
             item_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (plan_id, position) DO UPDATE SET description = excluded.description,
             item_id = excluded.item_id",
        params![
            plan,
            position(index)?,
            place.name,
            place.generated_description().as_str(),
            place.description().as_str(),
            place.item().map(|id| id.to_string()),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

fn position(index: usize) -> Result<i64, RepositoryError> {
    i64::try_from(index).map_err(boxed)
}

/// Saves the generations of the scene's images and clips; they never
/// change.
fn insert_generations(tx: &Transaction<'_>, scene: &Scene) -> Result<(), RepositoryError> {
    for image in scene.image().into_iter().chain(scene.pending()) {
        insert_generation(tx, &image.generation)?;
    }
    for clip in scene.clip().into_iter().chain(scene.pending_clip()) {
        insert_generation(tx, &clip.generation)?;
    }
    Ok(())
}

/// What a draft clip keeps for its final (#604), as stored. A draft whose
/// model or way a newer Bardo wrote reads as no draft: the clip stays, and
/// only its final is not offered.
fn clip_draft(
    (handle, model, way): (Option<String>, Option<String>, Option<String>),
) -> Option<ClipDraftOf> {
    let model = model?;
    let (provider, model) = model.split_once(':')?;
    Some(ClipDraftOf {
        handle: handle?,
        model: ClipModelRef::new(provider.parse().ok()?, model).ok()?,
        final_way: DraftFinal::from_code(&way?)?,
    })
}

/// Writes the scene's clips in place of the ones saved.
fn write_clips(
    tx: &Transaction<'_>,
    plan: &str,
    position: i64,
    scene: &Scene,
) -> Result<(), RepositoryError> {
    tx.execute(
        "DELETE FROM scene_clip WHERE plan_id = ?1 AND position = ?2",
        params![plan, position],
    )
    .map_err(boxed)?;
    for (slot, clip) in [(CURRENT, scene.clip()), (PENDING, scene.pending_clip())] {
        let Some(clip) = clip else {
            continue;
        };
        let (follows_file, follows_at) = follows_columns(clip)?;
        tx.execute(
            "INSERT INTO scene_clip (plan_id, position, slot, file, seconds, source_image_id,
                 generation_id, stretch_percent, follows_file, follows_at_ns, draft_handle,
                 draft_model, draft_final)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                plan,
                position,
                slot,
                clip.file,
                i64::from(clip.seconds),
                clip.source_image.to_string(),
                clip.generation.id.to_string(),
                clip.stretch.map_or(0, StretchLimit::percent),
                follows_file,
                follows_at,
                clip.draft.as_ref().map(|draft| draft.handle.as_str()),
                clip.draft.as_ref().map(|draft| draft.model.to_string()),
                clip.draft.as_ref().map(|draft| draft.final_way.code()),
            ],
        )
        .map_err(boxed)?;
    }
    Ok(())
}

fn insert_scene(
    tx: &Transaction<'_>,
    plan: &str,
    index: usize,
    scene: &Scene,
) -> Result<(), RepositoryError> {
    insert_generations(tx, scene)?;
    tx.execute(
        "INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt,
             prompt, image_file, image_generation_id, pending_file, pending_generation_id,
             failure, motion_prompt, clip_provider, clip_model, clip_failure, cast_members,
             planned_motion_prompt, place, image_portraits, pending_portraits, kind,
             product_image_id, shot_file, shot_image_id, shot_aspect, look, shot_look,
             shot_tones, product_checks, card, shot_card, objects, found_asset_id,
             found_in_point_ns, found_stretch_percent, matches_neighbour, reconstruction,
             follows_on, ends_on_image, continues, composition, composed_file,
             composed_fingerprint, composed_aspect, composed_length_ns, composed_marks,
             camera_position, camera_lens, camera_move, camera_learns, image_references,
             pending_references, motion_guide, shot_layout, extends_before,
             composition_proposed, custom, three_d)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
             ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33,
             ?34, ?35, ?36, ?37, ?38, ?39, ?40, ?41, ?42, ?43, ?44, ?45, ?46, ?47, ?48, ?49,
             ?50, ?51, ?52, ?53, ?54, ?55, ?56, ?57, ?58, ?59)",
        params![
            plan,
            position(index)?,
            millis(scene.start),
            millis(scene.end),
            scene.text,
            scene.generated_prompt().as_str(),
            scene.prompt().as_str(),
            scene.image().map(|image| image.file.as_str()),
            scene.image().map(|image| image.generation.id.to_string()),
            scene.pending().map(|image| image.file.as_str()),
            scene.pending().map(|image| image.generation.id.to_string()),
            scene.failure().map(|kind| kind.code()),
            scene.own_motion_prompt().map(ScenePrompt::as_str),
            scene.clip_model().map(|model| model.provider().code()),
            scene.clip_model().map(|model| model.model()),
            scene.clip_failure().map(|kind| kind.code()),
            cast_members(scene),
            scene.planned_motion().map(ScenePrompt::as_str),
            scene.place().map(position).transpose()?,
            portraits_used(scene.image_portraits()),
            portraits_used(scene.pending_portraits()),
            scene.kind().code(),
            scene.product_image().map(|image| image.to_string()),
            scene.shot().map(|shot| shot.file.as_str()),
            scene
                .shot()
                .and_then(|shot| shot.image)
                .map(|image| image.to_string()),
            scene.shot().map(|shot| shot.aspect.code()),
            look_code(scene),
            shot_look_code(scene),
            shot_tones_code(scene),
            product_checks_code(scene),
            scene.card(),
            scene.shot().and_then(|shot| shot.card.as_deref()),
            objects_code(scene.objects()),
            scene.found().map(|found| found.asset.to_string()),
            found_in_point_ns(scene)?,
            found_stretch_code(scene),
            scene.matches_neighbour(),
            scene.is_reconstruction(),
            scene.follows_on(),
            scene.ends_on_image(),
            scene.continues(),
            scene.composition().map(StoredComposition::text),
            scene.composed_clip().map(|clip| clip.file.as_str()),
            scene.composed_clip().map(|clip| clip.fingerprint.as_str()),
            scene.composed_clip().map(|clip| clip.aspect.code()),
            composed_length_ns(scene)?,
            scene.composed_marks().bits(),
            scene.camera().position,
            scene.camera().lens,
            scene.camera().movement,
            scene.camera().learns,
            drawn_references_code(scene.image_references()),
            drawn_references_code(scene.pending_references()),
            motion_guide_code(scene),
            shot_layout_code(scene),
            scene.extends_before(),
            scene.is_composition_proposed(),
            scene.custom().map(StoredCustomScene::text),
            scene.three_d().map(StoredThreeDScene::text),
        ],
    )
    .map_err(boxed)?;
    write_clips(tx, plan, position(index)?, scene)
}

/// Makes `plan` its project's plan with all its scenes, inside `tx`.
/// Adds a drawn backdrop's row.
pub(crate) fn insert_backdrop(
    conn: &Connection,
    backdrop: &ShotBackdropDrawing,
) -> Result<(), RepositoryError> {
    conn.execute(
        "INSERT INTO shot_backdrop (id, project_id, file, prompt, provider, model, job_id,
                                    drawn_at, kept)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            backdrop.id.to_string(),
            backdrop.project.to_string(),
            backdrop.file,
            backdrop.prompt,
            backdrop.provider.code(),
            backdrop.model,
            backdrop.job.map(|job| job.to_string()),
            to_unix_millis(backdrop.drawn_at),
            i64::from(backdrop.kept),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

/// Links what `scene` shows of the World to it (#825).
fn link_shown(
    tx: &Transaction<'_>,
    plan: &ScenePlan,
    index: usize,
    scene: &Scene,
) -> Result<(), RepositoryError> {
    crate::shown_picture::link_scene(
        tx,
        &plan.project.to_string(),
        &plan.id.to_string(),
        position(index)?,
        scene.composition(),
    )
}

pub(crate) fn write_scene_plan(
    tx: &Transaction<'_>,
    plan: &ScenePlan,
) -> Result<(), RepositoryError> {
    let id = plan.id.to_string();
    insert_generation(tx, &plan.generation)?;
    // Another plan of the project goes, its scenes with it (ON DELETE
    // CASCADE); this plan's scenes are written again below.
    tx.execute(
        "DELETE FROM scene_plan WHERE project_id = ?1 AND id <> ?2",
        params![plan.project.to_string(), id],
    )
    .map_err(boxed)?;
    tx.execute(
        "INSERT INTO scene_plan (project_id, id, profile_id, narration_id, generation_id,
             updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (project_id) DO UPDATE SET
             narration_id = excluded.narration_id,
             updated_at = excluded.updated_at",
        params![
            plan.project.to_string(),
            id,
            plan.owner.to_string(),
            plan.narration.to_string(),
            plan.generation.id.to_string(),
            to_unix_millis(plan.updated_at),
        ],
    )
    .map_err(boxed)?;
    tx.execute("DELETE FROM scene WHERE plan_id = ?1", [&id])
        .map_err(boxed)?;
    tx.execute("DELETE FROM scene_cast WHERE plan_id = ?1", [&id])
        .map_err(boxed)?;
    for (index, member) in plan.cast().iter().enumerate() {
        write_cast_member(tx, &id, index, member)?;
    }
    tx.execute("DELETE FROM scene_place WHERE plan_id = ?1", [&id])
        .map_err(boxed)?;
    for (index, place) in plan.places().iter().enumerate() {
        write_place(tx, &id, index, place)?;
    }
    for (index, scene) in plan.scenes().iter().enumerate() {
        insert_scene(tx, &id, index, scene)?;
        link_shown(tx, plan, index, scene)?;
    }
    Ok(())
}

impl ScenePlanRepository for Database {
    fn scene_plan(&self, project: VideoProjectId) -> Result<Option<ScenePlan>, RepositoryError> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, profile_id, narration_id, generation_id, updated_at
                 FROM scene_plan WHERE project_id = ?1",
                [project.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((id, owner, narration, generation_id, updated_at)) = row else {
            return Ok(None);
        };
        Ok(Some(
            ScenePlan::restore(ScenePlanRecord {
                id: ScenePlanId::from(uuid(&id)?),
                project,
                owner: ProfileId::from(uuid(&owner)?),
                narration: NarrationId::from(uuid(&narration)?),
                generation: generation(&conn, &generation_id)?,
                scenes: scenes(&conn, &id)?,
                updated_at: from_unix_millis(updated_at),
            })
            .with_cast(cast(&conn, &id)?)
            .with_places(places(&conn, &id)?),
        ))
    }

    fn save_scene_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        write_scene_plan(&tx, plan)?;
        tx.commit().map_err(boxed)
    }

    fn save_fitted_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        write_scene_plan(&tx, plan)?;
        // Its items go with it (ON DELETE CASCADE).
        tx.execute(
            "DELETE FROM timeline WHERE project_id = ?1",
            [plan.project.to_string()],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)
    }

    fn save_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        let scene = plan.scene(index).map_err(boxed)?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let id = plan.id.to_string();
        let saved = tx
            .execute(
                "UPDATE scene_plan SET updated_at = ?2 WHERE id = ?1",
                params![id, to_unix_millis(plan.updated_at)],
            )
            .map_err(boxed)?;
        if saved == 0 {
            return Err(invalid(format!("plan {id} is not saved")));
        }
        insert_generations(&tx, scene)?;
        let updated = tx
            .execute(
                "UPDATE scene SET prompt = ?3, image_file = ?4, image_generation_id = ?5,
                     pending_file = ?6, pending_generation_id = ?7, failure = ?8,
                     motion_prompt = ?9, clip_provider = ?10, clip_model = ?11,
                     clip_failure = ?12, image_portraits = ?13, pending_portraits = ?14,
                     kind = ?15, product_image_id = ?16, shot_file = ?17,
                     shot_image_id = ?18, shot_aspect = ?19, look = ?20, shot_look = ?21,
                     shot_tones = ?22, product_checks = ?23, card = ?24, shot_card = ?25,
                     found_asset_id = ?26, found_in_point_ns = ?27,
                     found_stretch_percent = ?28, matches_neighbour = ?29,
                     reconstruction = ?30, follows_on = ?31, ends_on_image = ?32,
                     composition = ?33, composed_file = ?34, composed_fingerprint = ?35,
                     composed_aspect = ?36, composed_length_ns = ?37, composed_marks = ?38,
                     camera_position = ?39, camera_lens = ?40, camera_move = ?41,
                     camera_learns = ?42, image_references = ?43, pending_references = ?44,
                     motion_guide = ?45, shot_layout = ?46,
                     extends_before = ?47, composition_proposed = ?48
                 WHERE plan_id = ?1 AND position = ?2",
                params![
                    id,
                    position(index)?,
                    scene.prompt().as_str(),
                    scene.image().map(|image| image.file.as_str()),
                    scene.image().map(|image| image.generation.id.to_string()),
                    scene.pending().map(|image| image.file.as_str()),
                    scene.pending().map(|image| image.generation.id.to_string()),
                    scene.failure().map(|kind| kind.code()),
                    scene.own_motion_prompt().map(ScenePrompt::as_str),
                    scene.clip_model().map(|model| model.provider().code()),
                    scene.clip_model().map(|model| model.model()),
                    scene.clip_failure().map(|kind| kind.code()),
                    portraits_used(scene.image_portraits()),
                    portraits_used(scene.pending_portraits()),
                    scene.kind().code(),
                    scene.product_image().map(|image| image.to_string()),
                    scene.shot().map(|shot| shot.file.as_str()),
                    scene
                        .shot()
                        .and_then(|shot| shot.image)
                        .map(|image| image.to_string()),
                    scene.shot().map(|shot| shot.aspect.code()),
                    look_code(scene),
                    shot_look_code(scene),
                    shot_tones_code(scene),
                    product_checks_code(scene),
                    scene.card(),
                    scene.shot().and_then(|shot| shot.card.as_deref()),
                    scene.found().map(|found| found.asset.to_string()),
                    found_in_point_ns(scene)?,
                    found_stretch_code(scene),
                    scene.matches_neighbour(),
                    scene.is_reconstruction(),
                    scene.follows_on(),
                    scene.ends_on_image(),
                    scene.composition().map(StoredComposition::text),
                    scene.composed_clip().map(|clip| clip.file.as_str()),
                    scene.composed_clip().map(|clip| clip.fingerprint.as_str()),
                    scene.composed_clip().map(|clip| clip.aspect.code()),
                    composed_length_ns(scene)?,
                    scene.composed_marks().bits(),
                    scene.camera().position,
                    scene.camera().lens,
                    scene.camera().movement,
                    scene.camera().learns,
                    drawn_references_code(scene.image_references()),
                    drawn_references_code(scene.pending_references()),
                    motion_guide_code(scene),
                    shot_layout_code(scene),
                    scene.extends_before(),
                    scene.is_composition_proposed(),
                ],
            )
            .map_err(boxed)?;
        if updated == 0 {
            return Err(invalid(format!("plan {id} has no scene {index}")));
        }
        write_clips(&tx, &id, position(index)?, scene)?;
        link_shown(&tx, plan, index, scene)?;
        tx.commit().map_err(boxed)
    }

    fn save_custom_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        let scene = plan
            .scene(index)
            .map_err(|error| invalid(error.to_string()))?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let id = plan.id.to_string();
        tx.execute(
            "UPDATE scene_plan SET updated_at = ?2 WHERE id = ?1",
            params![id, to_unix_millis(plan.updated_at)],
        )
        .map_err(boxed)?;
        let updated = tx
            .execute(
                "UPDATE scene SET kind = ?3, failure = ?4, custom = ?5
                 WHERE plan_id = ?1 AND position = ?2",
                params![
                    id,
                    position(index)?,
                    scene.kind().code(),
                    scene.failure().map(|kind| kind.code()),
                    scene.custom().map(StoredCustomScene::text),
                ],
            )
            .map_err(boxed)?;
        if updated == 0 {
            return Err(invalid(format!("plan {id} has no scene {index}")));
        }
        tx.commit().map_err(boxed)
    }

    fn save_three_d_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        let scene = plan
            .scene(index)
            .map_err(|error| invalid(error.to_string()))?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let id = plan.id.to_string();
        tx.execute(
            "UPDATE scene_plan SET updated_at = ?2 WHERE id = ?1",
            params![id, to_unix_millis(plan.updated_at)],
        )
        .map_err(boxed)?;
        let updated = tx
            .execute(
                "UPDATE scene SET kind = ?3, failure = ?4, three_d = ?5
                 WHERE plan_id = ?1 AND position = ?2",
                params![
                    id,
                    position(index)?,
                    scene.kind().code(),
                    scene.failure().map(|kind| kind.code()),
                    scene.three_d().map(StoredThreeDScene::text),
                ],
            )
            .map_err(boxed)?;
        if updated == 0 {
            return Err(invalid(format!("plan {id} has no scene {index}")));
        }
        tx.commit().map_err(boxed)
    }

    fn save_cast_member(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        let member = plan
            .cast_member(index)
            .map_err(|error| invalid(error.to_string()))?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let id = plan.id.to_string();
        let saved = tx
            .execute(
                "UPDATE scene_plan SET updated_at = ?2 WHERE id = ?1",
                params![id, to_unix_millis(plan.updated_at)],
            )
            .map_err(boxed)?;
        if saved == 0 {
            return Err(invalid(format!("plan {id} is not saved")));
        }
        write_cast_member(&tx, &id, index, member)?;
        tx.commit().map_err(boxed)
    }

    fn save_place(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        let place = plan
            .place(index)
            .map_err(|error| invalid(error.to_string()))?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let id = plan.id.to_string();
        let saved = tx
            .execute(
                "UPDATE scene_plan SET updated_at = ?2 WHERE id = ?1",
                params![id, to_unix_millis(plan.updated_at)],
            )
            .map_err(boxed)?;
        if saved == 0 {
            return Err(invalid(format!("plan {id} is not saved")));
        }
        write_place(&tx, &id, index, place)?;
        tx.commit().map_err(boxed)
    }

    fn shot_backdrops(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<ShotBackdropDrawing>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT id, file, prompt, provider, model, job_id, drawn_at, kept
                 FROM shot_backdrop WHERE project_id = ?1
                 ORDER BY drawn_at DESC, id",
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
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            })
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(id, file, prompt, provider, model, job, drawn_at, kept)| {
                Ok(ShotBackdropDrawing {
                    id: BackdropId::from(uuid(&id)?),
                    project,
                    file,
                    prompt,
                    provider: provider.parse::<Provider>().map_err(boxed)?,
                    model,
                    job: job.as_deref().map(uuid).transpose()?.map(JobId::from),
                    drawn_at: from_unix_millis(drawn_at),
                    kept: kept != 0,
                })
            })
            .collect()
    }

    fn add_shot_backdrop(&self, backdrop: &ShotBackdropDrawing) -> Result<(), RepositoryError> {
        insert_backdrop(&self.conn(), backdrop)
    }

    fn keep_shot_backdrop(&self, backdrop: BackdropId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE shot_backdrop SET kept = 1 WHERE id = ?1",
                [backdrop.to_string()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn remove_shot_backdrop(&self, backdrop: BackdropId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM shot_backdrop WHERE id = ?1",
                [backdrop.to_string()],
            )
            .map_err(boxed)?;
        Ok(())
    }
}

/// Marks the script of every 3D scene in `conn` as one from elsewhere
/// (#736): it came in a backup or a package, which anyone may have written,
/// and runs only once the user draws its scene.
pub(crate) fn scripts_from_outside(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    let scenes: Vec<(String, i64, String)> = conn
        .prepare("SELECT plan_id, position, three_d FROM scene WHERE three_d IS NOT NULL")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut save =
        conn.prepare("UPDATE scene SET three_d = ?3 WHERE plan_id = ?1 AND position = ?2")?;
    for (plan, position, text) in scenes {
        let marked = (StoredThreeDScene::read(text.clone()))
            .from_outside()
            .text();
        if marked != text {
            save.execute(rusqlite::params![plan, position, marked])?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        Alignment, CastDraft, Channel, ChannelDetails, ChannelDraft, ChannelRepository, CharTiming,
        Generation, GenerationId, GenerationPresets, JobId, Narration, Niche, PlaceDraft,
        PlanDraft, ProfileRepository, Provider, SceneDraft, ScriptText, TemplateBody, TemplateKind,
        TemplateRepository, TemplateUsed, TemplateVersion, Theme, ThemeIdea, ThemeRepository,
        TokenUsage, UiLanguage, UserProfile, VideoProject, VoiceRef, WordTimings,
    };

    use bardo_domain::{SceneChatMessage, SceneChatRepository};

    use super::*;

    const TEXT: &str = "A probe left. It never came back.";

    fn time(secs: u64) -> SystemTime {
        // Whole milliseconds, as stored.
        SystemTime::UNIX_EPOCH + Duration::from_millis(secs * 1000 + 250)
    }

    pub(crate) struct Setup {
        pub(crate) db: std::rc::Rc<Database>,
        pub(crate) project: VideoProject,
        template: TemplateVersion,
        narration: Narration,
    }

    fn setup() -> Setup {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        let space = crate::project::test_project(&db, profile.id);
        video_in(std::rc::Rc::new(db), profile.id, space)
    }

    /// A narrated video of a new channel in project `space`.
    pub(crate) fn video_in(
        db: std::rc::Rc<Database>,
        owner: ProfileId,
        space: bardo_domain::ProjectId,
    ) -> Setup {
        let details = ChannelDetails::validate(ChannelDraft {
            // One name per channel of a profile.
            name: format!("Space {}", Uuid::new_v4()),
            ..ChannelDraft::default()
        })
        .unwrap();
        let channel = Channel::new(owner, space, details);
        ChannelRepository::save(&*db, &channel).unwrap();
        let mut theme = Theme::suggested(
            owner,
            channel.id,
            Niche::new("space history").unwrap(),
            ThemeIdea::new("The lost probe", "").unwrap(),
            time(1_800_000_000),
            0,
            None,
        );
        db.save_themes(std::slice::from_ref(&theme)).unwrap();
        let project = theme.approve(time(1_800_000_001)).unwrap();
        db.start_project(&theme, &project).unwrap();
        // The second video of a profile uses the first one's template.
        let template = db
            .template_versions(owner, None, TemplateKind::ImagePrompt)
            .unwrap()
            .pop()
            .unwrap_or_else(|| {
                let template = TemplateVersion::first(
                    owner,
                    TemplateBody::new(
                        TemplateKind::ImagePrompt,
                        "Rules.",
                        "{{narration_sentences}}",
                    )
                    .unwrap(),
                    time(1_800_000_002),
                );
                db.add_template_version(&template).unwrap();
                template
            });
        let alignment = Alignment {
            chars: TEXT
                .chars()
                .enumerate()
                .map(|(n, c)| CharTiming {
                    text: c.to_string(),
                    start: Duration::from_millis(n as u64 * 80),
                    end: Duration::from_millis(n as u64 * 80 + 80),
                })
                .collect(),
        };
        let narration = Narration {
            id: NarrationId::new(),
            project: project.id,
            owner,
            text: ScriptText::new(TEXT).unwrap(),
            source: bardo_domain::NarrationSource::Generated {
                voice: VoiceRef::elevenlabs("FrS6cKLB1wg4WYgPa9GW", "Wyatt").unwrap(),
                presets: GenerationPresets::default(),
                model: "eleven_multilingual_v2".into(),
                billed_characters: 33,
            },
            audio_file: "narration.mp3".into(),
            duration: Duration::from_millis(3_000),
            words: WordTimings::from_alignment(TEXT, &alignment),
            generated_at: time(1_800_000_003),
            job: None,
        };
        Setup {
            db,
            project,
            template,
            narration,
        }
    }

    fn generation(s: &Setup, provider: Provider, output: &str) -> Generation {
        Generation {
            id: GenerationId::new(),
            owner: s.project.owner,
            project: s.project.id,
            provider,
            model: "model".into(),
            template: TemplateUsed {
                id: s.template.id,
                number: s.template.number,
            },
            instructions: "Rules.".into(),
            prompt: "Plan the scenes, açaí 🚀.".into(),
            output: output.into(),
            usage: TokenUsage {
                input_tokens: 120,
                output_tokens: 1_290,
                cached_input_tokens: 0,
            },
            generated_at: time(1_800_000_010),
            job: Some(JobId::new()),
        }
    }

    pub(crate) fn plan(s: &Setup) -> ScenePlan {
        ScenePlan::from_drafts(
            generation(s, Provider::Claude, "{\"scenes\": []}"),
            &s.narration,
            vec![CastDraft {
                name: "the engineer".into(),
                description: "A woman in her thirties, short black hair.".into(),
                character: None,
                kind: bardo_domain::CastKind::Person,
            }],
            vec![
                SceneDraft {
                    first_sentence: 0,
                    prompt: "The engineer watches a probe leave Earth.".into(),
                    cast: vec![0],
                    motion: "Slow push in on the engineer.".into(),
                    ..SceneDraft::default()
                },
                SceneDraft {
                    first_sentence: 1,
                    prompt: "Empty space.".into(),
                    ..SceneDraft::default()
                },
            ],
            time(1_800_000_011),
        )
        .unwrap()
    }

    fn image(s: &Setup, file: &str) -> SceneImage {
        SceneImage {
            file: file.into(),
            generation: generation(s, Provider::Gemini, file),
        }
    }

    #[test]
    fn a_plan_round_trips_with_its_scenes_and_images() {
        let s = setup();
        let mut plan = plan(&s);
        let scene = plan.scene_mut(0, time(1_800_000_012)).unwrap();
        scene.edit_prompt(ScenePrompt::new("A probe leaves Earth at dawn.").unwrap());
        scene.add_image(image(&s, "one.png"));
        scene.add_image(image(&s, "two.png"));
        plan.scene_mut(1, time(1_800_000_013))
            .unwrap()
            .fail(JobFailureKind::Declined);

        s.db.save_scene_plan(&plan).unwrap();

        assert_eq!(s.db.scene_plan(s.project.id).unwrap(), Some(plan));
        assert_eq!(s.db.scene_plan(VideoProjectId::new()).unwrap(), None);
    }

    fn clip(s: &Setup, file: &str, source: &SceneImage) -> SceneClip {
        SceneClip {
            draft: None,
            follows: None,
            file: file.into(),
            seconds: 6,
            stretch: None,
            source_image: source.generation.id,
            generation: generation(s, Provider::Higgsfield, file),
        }
    }

    #[test]
    fn clips_round_trip_with_the_scene_s_motion_prompt_and_model() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let still = image(&s, "still.png");
        let scene = plan.scene_mut(0, time(1_800_000_030)).unwrap();
        scene.add_image(still.clone());
        scene.set_motion_prompt(Some(ScenePrompt::new("Slow push in.").unwrap()));
        scene.set_clip_model(Some(
            bardo_domain::ClipModelRef::new(Provider::Higgsfield, "minimax/h3/image-to-video")
                .unwrap(),
        ));
        scene.add_clip(clip(&s, "one.mp4", &still));
        scene.accept_clip().unwrap();
        // A new one made to play slowed waits beside it, a draft (#604).
        scene.add_clip(SceneClip {
            stretch: Some(StretchLimit::default()),
            draft: Some(ClipDraftOf {
                handle: "2428803a-33a6-42e4-9627-6133b90b02ef".into(),
                model: ClipModelRef::new(Provider::HiggsfieldPlan, "seedance_2_0/1080p").unwrap(),
                final_way: DraftFinal::Upscale,
            }),
            ..clip(&s, "two.mp4", &still)
        });
        scene.fail_clip(JobFailureKind::Declined);
        s.db.save_scene(&plan, 0).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        // Accepting and going back to the still empty the slots again.
        let scene = plan.scene_mut(0, time(1_800_000_031)).unwrap();
        scene.accept_clip().unwrap();
        scene.remove_clip();
        scene.set_motion_prompt(None);
        scene.set_clip_model(None);
        s.db.save_scene(&plan, 0).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        // A whole plan saved with clips reads back the same.
        let scene = plan.scene_mut(1, time(1_800_000_032)).unwrap();
        let other = image(&s, "other.png");
        scene.add_image(other.clone());
        scene.add_clip(SceneClip {
            stretch: Some(StretchLimit::new(65)),
            ..clip(&s, "three.mp4", &other)
        });
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap(), Some(plan));
    }

    #[test]
    fn follow_on_switches_and_the_frame_a_clip_started_from_round_trip() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let now = time(1_800_000_040);
        plan.set_follow_on(1, true, now).unwrap();
        plan.set_ends_on_image(1, true, now).unwrap();
        plan.set_extends_before(1, true, now).unwrap();
        let still = image(&s, "still.png");
        let scene = plan.scene_mut(1, now).unwrap();
        scene.add_image(still.clone());
        scene.add_clip(SceneClip {
            follows: Some(FrameSource::Video {
                file: "before.mp4".into(),
                at: bardo_domain::frame_time(149),
            }),
            ..clip(&s, "one.mp4", &still)
        });
        scene.accept_clip().unwrap();
        scene.add_clip(SceneClip {
            follows: Some(FrameSource::Still {
                file: "before.png".into(),
            }),
            ..clip(&s, "two.mp4", &still)
        });
        s.db.save_scene(&plan, 1).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        // Off again, and saved as a whole plan.
        plan.set_follow_on(1, false, now).unwrap();
        s.db.save_scene_plan(&plan).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert!(!stored.scenes()[1].follows_on() && stored.scenes()[1].ends_on_image());
    }

    #[test]
    fn a_clip_from_before_stretching_plays_at_its_own_speed() {
        let s = setup();
        let mut plan = plan(&s);
        let still = image(&s, "still.png");
        let scene = plan.scene_mut(0, time(1_800_000_030)).unwrap();
        scene.add_image(still.clone());
        scene.add_clip(clip(&s, "one.mp4", &still));
        scene.accept_clip().unwrap();
        s.db.save_scene_plan(&plan).unwrap();
        {
            // As the database was before migration 64 (and the ones after),
            // then migrated.
            let mut conn = s.db.conn();
            crate::sharing::undo_for_tests(&conn);
            conn.execute_batch(
                "ALTER TABLE video_metadata DROP COLUMN titles;
                 ALTER TABLE localization DROP COLUMN opening;
                 ALTER TABLE video_project DROP COLUMN opening_text;
                 ALTER TABLE video_project DROP COLUMN hook_model;
                 ALTER TABLE theme DROP COLUMN hook_confidence;
                 ALTER TABLE theme DROP COLUMN hook_score;
                 ALTER TABLE theme DROP COLUMN first_line;
                 ALTER TABLE theme DROP COLUMN video_format;
                 DROP TABLE scene_chat_message;
                 DROP INDEX template_version_number;
                 ALTER TABLE template_version DROP COLUMN owner_project_id;
                 DROP INDEX persona_profile_name;
                 ALTER TABLE persona DROP COLUMN owner_project_id;
                 CREATE UNIQUE INDEX persona_profile_name
                     ON persona (profile_id, name COLLATE NOCASE);
                 ALTER TABLE scene_plan DROP COLUMN picks_changed;
                 ALTER TABLE scene DROP COLUMN objects;
                 ALTER TABLE scene_place DROP COLUMN item_id;
                 ALTER TABLE scene_cast DROP COLUMN kind;
                 ALTER TABLE scene_cast DROP COLUMN character_id;
                 DROP TABLE video_cast_pick; DROP TABLE reference_picture; DROP TABLE character;
                 DROP TABLE deleted_work;
                 ALTER TABLE video_project DROP COLUMN archived_at;
                 ALTER TABLE video_project DROP COLUMN folder_project_id;
                 ALTER TABLE video_project DROP COLUMN folder_name;
                 ALTER TABLE user_profile DROP COLUMN first_steps_skipped;
                 ALTER TABLE user_profile DROP COLUMN base_folder;
                 DROP INDEX channel_project; ALTER TABLE channel DROP COLUMN owner_project_id;
                 DROP TABLE project;
                 DROP INDEX job_owner_project; ALTER TABLE job DROP COLUMN owner_project_id;
                 ALTER TABLE job DROP COLUMN project_name; ALTER TABLE job DROP COLUMN channel_name;
                 ALTER TABLE job DROP COLUMN video_title;
                 DROP INDEX cost_record_owner_project;
                 ALTER TABLE cost_record DROP COLUMN owner_project_id;
                 ALTER TABLE cost_record DROP COLUMN project_name;
                 ALTER TABLE cost_record DROP COLUMN channel_name;
                 ALTER TABLE cost_record DROP COLUMN video_title;
                 DROP TABLE ad_export; DROP TABLE ad_window; DROP TABLE ad_texts;
                 DROP TABLE export_ad_review;
                 DROP TABLE publication_ad_review;
                 ALTER TABLE scene DROP COLUMN shot_card;
                 ALTER TABLE scene DROP COLUMN card;
                 DROP TABLE end_card;
                 DROP TABLE product_concept;
                 ALTER TABLE scene DROP COLUMN product_checks;
                 DROP TABLE shot_backdrop;
                 ALTER TABLE scene DROP COLUMN shot_tones;
                 ALTER TABLE scene DROP COLUMN shot_look;
                 ALTER TABLE scene DROP COLUMN look;
                 ALTER TABLE scene DROP COLUMN shot_aspect;
                 ALTER TABLE scene DROP COLUMN shot_image_id;
                 ALTER TABLE scene DROP COLUMN shot_file;
                 ALTER TABLE scene DROP COLUMN product_image_id;
                 ALTER TABLE scene DROP COLUMN kind;
                 DROP TABLE claims_check_statement; DROP TABLE claims_check;
                 DROP TABLE ad_brief_claim; DROP TABLE ad_brief;
                 DROP TABLE ad_angle_claim; DROP TABLE ad_angle; DROP TABLE loose_audience;
                 DROP INDEX video_project_product;
                 ALTER TABLE video_project DROP COLUMN product_id;
                 DROP TABLE product_claim; DROP TABLE product_sheet_source;
                 DROP TABLE product_sheet_alternative; DROP TABLE product_sheet_objection;
                 DROP TABLE product_sheet_segment; DROP TABLE product_sheet;
                 ALTER TABLE cost_record DROP COLUMN cache_read_tokens;
                 ALTER TABLE cost_record DROP COLUMN cache_write_tokens;
                 ALTER TABLE cost_record DROP COLUMN searches;
                 ALTER TABLE video_project DROP COLUMN spend_cap_kind;
                 ALTER TABLE scene_cast DROP COLUMN described_only;
                 ALTER TABLE scene DROP COLUMN pending_portraits;
                 ALTER TABLE scene DROP COLUMN image_portraits;
                 DROP TABLE product_logo; DROP TABLE product_image; DROP TABLE product;
                 ALTER TABLE job DROP COLUMN paid_call;
                 ALTER TABLE scene_clip DROP COLUMN stretch_percent;
                 ALTER TABLE channel DROP COLUMN clip_stretch_percent;
                 ALTER TABLE channel DROP COLUMN clip_fit;
                 PRAGMA user_version = 63;",
            )
            .unwrap();
            crate::migrations::run(&mut conn).unwrap();
        }
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].clip().unwrap().stretch, None);
        assert_eq!(stored, plan);
    }

    #[test]
    fn the_cast_round_trips_and_a_member_saves_alone() {
        let s = setup();
        let mut plan = plan(&s);
        assert_eq!(plan.cast().len(), 1);
        assert_eq!(plan.scenes()[0].cast(), [0]);
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        let engineer = plan.cast_mut(0, time(1_800_000_040)).unwrap();
        engineer.set_portrait(image(&s, "cast-1.png"));
        s.db.save_cast_member(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert_eq!(
            stored.scenes()[0].planned_motion().map(ScenePrompt::as_str),
            Some("Slow push in on the engineer.")
        );

        let engineer = plan.cast_mut(0, time(1_800_000_041)).unwrap();
        engineer.edit_description(ScenePrompt::new("A woman, grey hair.").unwrap());
        engineer.fail(JobFailureKind::Declined);
        s.db.save_cast_member(&plan, 0).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));
        assert!(s.db.save_cast_member(&plan, 4).is_err());

        // The choice to draw them from the description alone is kept, by
        // itself and with the whole plan.
        let engineer = plan.cast_mut(0, time(1_800_000_042)).unwrap();
        engineer.set_described_only(true);
        s.db.save_cast_member(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(stored.cast()[0].is_described_only());
        assert_eq!(stored, plan);
        // A three-view sheet (#680) is kept with the portrait it is of,
        // by itself and with the whole plan, and goes when it is removed.
        let engineer = plan.cast_mut(0, time(1_800_000_042)).unwrap();
        engineer.set_described_only(false);
        let portrait = image(&s, "cast-2.png");
        engineer.set_portrait(portrait.clone());
        engineer.set_sheet(image(&s, "sheet-1.png"), portrait.generation.id);
        s.db.save_cast_member(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.cast()[0].sheet().unwrap().file, "sheet-1.png");
        assert_eq!(stored, plan);
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));
        let engineer = plan.cast_mut(0, time(1_800_000_042)).unwrap();
        engineer.remove_sheet();
        s.db.save_cast_member(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.cast()[0].stored_sheet(), None);
        // A recurring object (#361) is kept as one.
        let object = plan.cast()[0]
            .clone()
            .with_kind(bardo_domain::CastKind::Object);
        *plan.cast_mut(0, time(1_800_000_043)).unwrap() = object;
        s.db.save_cast_member(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.cast()[0].kind(), bardo_domain::CastKind::Object);
        assert_eq!(stored, plan);
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        let other = self::plan(&s);
        s.db.save_scene_plan(&other).unwrap();
        assert!(
            s.db.save_cast_member(&plan, 0).is_err(),
            "the replaced plan is gone"
        );
    }

    #[test]
    fn the_portraits_an_image_was_drawn_with_round_trip() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let portrait = image(&s, "cast-1.png");
        let used = Some(vec![(0, Some(portrait.generation.id)), (2, None)]);

        // An image from before portraits were recorded has none, and one
        // drawn showing nobody has an empty list: the two stay apart.
        let scene = plan.scene_mut(0, time(1_800_000_050)).unwrap();
        scene.add_image(image(&s, "one.png"));
        scene.add_image_drawn_with(image(&s, "two.png"), used.clone());
        let scene = plan.scene_mut(1, time(1_800_000_050)).unwrap();
        scene.add_image_drawn_with(image(&s, "three.png"), Some(Vec::new()));
        s.db.save_scene(&plan, 0).unwrap();
        s.db.save_scene(&plan, 1).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].image_portraits(), None);
        assert_eq!(stored.scenes()[0].pending_portraits(), used.as_ref());
        assert_eq!(stored.scenes()[1].image_portraits(), Some(&Vec::new()));
        assert_eq!(stored, plan);

        // Accepted, the new image's portraits become the scene's, with the
        // whole plan saved too.
        plan.scene_mut(0, time(1_800_000_051))
            .unwrap()
            .accept_image()
            .unwrap();
        s.db.save_scene_plan(&plan).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].image_portraits(), used.as_ref());
        assert_eq!(stored, plan);
    }

    #[test]
    fn a_portrait_record_that_does_not_read_counts_as_not_recorded() {
        let id = GenerationId::new();
        assert_eq!(parse_portraits_used(None), None);
        assert_eq!(parse_portraits_used(Some("")), Some(Vec::new()));
        assert_eq!(
            parse_portraits_used(Some(&format!("0:{id},2:-"))),
            Some(vec![(0, Some(id)), (2, None)])
        );
        for broken in ["0", "x:-", "0:not-an-id", &format!("0:{id},1")] {
            assert_eq!(parse_portraits_used(Some(broken)), None, "{broken}");
        }
    }

    #[test]
    fn places_round_trip_and_one_saves_alone() {
        let s = setup();
        let mut plan = ScenePlan::from_draft(
            generation(&s, Provider::Claude, "{\"scenes\": []}"),
            &s.narration,
            PlanDraft {
                maps: false,
                custom: false,
                found: Vec::new(),
                product: None,
                cast: Vec::new(),
                places: vec![PlaceDraft {
                    item: None,
                    name: "the control room".into(),
                    description: "A dim 1970s control room, green screens, night.".into(),
                }],
                scenes: vec![
                    SceneDraft {
                        first_sentence: 0,
                        prompt: "In the control room, a probe leaves on a screen.".into(),
                        place: Some(0),
                        ..SceneDraft::default()
                    },
                    SceneDraft {
                        first_sentence: 1,
                        prompt: "Empty space.".into(),
                        ..SceneDraft::default()
                    },
                ],
                composed: None,
            },
            time(1_800_000_011),
        )
        .unwrap();
        assert_eq!(plan.places().len(), 1);
        assert_eq!(plan.scenes()[0].place(), Some(0));
        assert_eq!(plan.scenes()[1].place(), None);
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        let room = plan.place_mut(0, time(1_800_000_050)).unwrap();
        assert!(room.edit_description(ScenePrompt::new("A bright modern control room.").unwrap()));
        s.db.save_place(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert!(stored.places()[0].is_edited());
        assert_eq!(
            stored.places()[0].generated_description().as_str(),
            "A dim 1970s control room, green screens, night."
        );
        assert!(s.db.save_place(&plan, 3).is_err());

        // Saving the whole plan again keeps the places, and a plan without
        // any leaves none behind.
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));
        let other = self::plan(&s);
        s.db.save_scene_plan(&other).unwrap();
        assert!(
            s.db.scene_plan(s.project.id)
                .unwrap()
                .unwrap()
                .places()
                .is_empty()
        );
        assert!(
            s.db.save_place(&plan, 0).is_err(),
            "the replaced plan is gone"
        );
    }

    #[test]
    fn found_scenes_round_trip_and_read_as_drawn_once_their_asset_is_gone() {
        use bardo_domain::{
            AssetSource, FoundShot, MediaAsset, MediaAssetRepository, MediaKind, PictureSize,
        };
        let s = setup();
        let asset = |kind: MediaKind, file: &str, length: Duration| MediaAsset {
            id: MediaAssetId::new(),
            project: s.project.id,
            owner: s.project.owner,
            kind,
            source: AssetSource::Found,
            file: file.into(),
            name: file.into(),
            duration: length,
            picture: Some(PictureSize::new(640, 360)),
            imported_at: time(1_800_000_020),
        };
        let footage = asset(MediaKind::Video, "media-f.mp4", Duration::from_secs(9));
        let picture = asset(MediaKind::Picture, "media-p.jpg", Duration::ZERO);
        s.db.save_media_asset(&footage).unwrap();
        s.db.save_media_asset(&picture).unwrap();
        let mut plan = plan(&s);
        let now = time(1_800_000_021);
        plan.set_scene_found(
            0,
            FoundShot::footage(
                footage.id,
                "ignored.mp4",
                Duration::from_secs(1),
                Some(StretchLimit::new(25)),
            ),
            now,
        )
        .unwrap();
        plan.set_found_in_point(0, Duration::from_millis(900), now)
            .unwrap();
        plan.set_scene_found(1, FoundShot::picture(picture.id, "media-p.jpg"), now)
            .unwrap();
        plan.set_reconstruction(1, true, now).unwrap();
        s.db.save_scene_plan(&plan).unwrap();

        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        let shown = stored.scenes()[0].found().unwrap();
        assert_eq!(stored.scenes()[0].kind(), SceneKind::Found);
        assert_eq!(
            (shown.file.as_str(), shown.footage),
            ("media-f.mp4", Some(Duration::from_secs(9))),
            "the asset's own file and length"
        );
        assert_eq!(shown.in_point, Duration::from_millis(900));
        assert_eq!(shown.stretch, Some(StretchLimit::new(25)));
        assert_eq!(stored.scenes()[1].picture(), Some("media-p.jpg"));
        assert!(stored.scenes()[1].is_reconstruction());
        assert!(stored.scenes()[0].matches_neighbour());

        // One scene saved alone keeps its found columns.
        let mut plan = stored;
        plan.set_matches_neighbour(0, false, now).unwrap();
        plan.set_found_in_point(0, Duration::from_secs(2), now)
            .unwrap();
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(!stored.scenes()[0].matches_neighbour());
        assert_eq!(
            stored.scenes()[0].found().unwrap().in_point,
            Duration::from_secs(2)
        );

        // The picture's asset goes: its scene is a drawn one again.
        s.db.conn()
            .execute(
                "DELETE FROM media_asset WHERE id = ?1",
                [picture.id.to_string()],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[1].kind(), SceneKind::Drawn);
        assert!(stored.scenes()[1].found().is_none());
    }

    #[test]
    fn an_ads_scene_kinds_and_composed_pictures_round_trip() {
        use bardo_domain::{ProductImageKind, ProductPictures};
        let s = setup();
        let (screen, photo) = (ProductImageId::new(), ProductImageId::new());
        let pictures = ProductPictures::new(vec![
            (screen, ProductImageKind::Screen),
            (photo, ProductImageKind::Photo),
        ]);
        let mut plan = ScenePlan::from_draft(
            generation(&s, Provider::Claude, "{\"scenes\": []}"),
            &s.narration,
            PlanDraft {
                maps: false,
                custom: false,
                found: Vec::new(),
                product: Some(pictures.clone()),
                cast: Vec::new(),
                places: Vec::new(),
                scenes: vec![
                    SceneDraft {
                        first_sentence: 0,
                        prompt: "The app's first screen.".into(),
                        kind: "product_shot".into(),
                        product_image: Some(1),
                        ..SceneDraft::default()
                    },
                    SceneDraft {
                        first_sentence: 1,
                        prompt: "The product over the call to action.".into(),
                        kind: "end_card".into(),
                        ..SceneDraft::default()
                    },
                ],
                composed: None,
            },
            time(1_800_000_011),
        )
        .unwrap();
        assert_eq!(plan.scenes()[0].kind(), SceneKind::ProductShot);
        assert_eq!(plan.scenes()[0].product_image(), Some(photo));
        assert_eq!(plan.scenes()[1].kind(), SceneKind::EndCard);
        assert_eq!(plan.scenes()[1].product_image(), Some(screen));
        s.db.save_scene_plan(&plan).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().as_ref(), Some(&plan));

        // Its composed picture is saved with the scene alone.
        let look = ShotLook {
            layout: Some(bardo_domain::ProductLayout::Card),
            placement: bardo_domain::ShotPlacement::Right,
            backdrop: bardo_domain::ShotBackdrop::Drawn(BackdropId::new()),
        };
        let shot = ComposedShot {
            file: "shot-0.png".into(),
            image: Some(photo),
            card: None,
            aspect: AspectRatio::Vertical,
            look: Some(look),
            layout: Some(ProductLayout::Cutout),
            tones: vec![ShotColor([1, 2, 3]), ShotColor([200, 100, 0])],
        };
        plan.set_shot_look(0, look, time(1_800_000_019)).unwrap();
        plan.scene_mut(0, time(1_800_000_020))
            .unwrap()
            .add_shot(shot.clone());
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert_eq!(stored.scenes()[0].shot(), Some(&shot));
        assert_eq!(stored.scenes()[0].look(), look);
        assert_eq!(stored.scenes()[0].picture(), Some("shot-0.png"));
        assert_eq!(stored.scenes()[1].shot(), None);
        assert_eq!(stored.scenes()[1].look(), ShotLook::default());

        // The end card's design and its picture's, by fingerprint (#281);
        // a card of text shows no image.
        plan.set_end_card("card-a".into(), time(1_800_000_021))
            .unwrap();
        let card = ComposedShot {
            file: "card-1.png".into(),
            image: None,
            card: Some("card-a".into()),
            aspect: AspectRatio::Vertical,
            look: Some(ShotLook::default()),
            layout: None,
            tones: Vec::new(),
        };
        plan.scene_mut(1, time(1_800_000_022))
            .unwrap()
            .add_shot(card.clone());
        s.db.save_scene(&plan, 1).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[1].card(), Some("card-a"));
        assert_eq!(stored.scenes()[1].shot(), Some(&card));
        // It shows another image than the scene's: composed again.
        assert!(stored.scenes()[1].needs_shot(AspectRatio::Vertical, &[]));
        plan.set_end_card("card-b".into(), time(1_800_000_023));
        s.db.save_scene(&plan, 1).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[1].card(), Some("card-b"));

        // A look that will not read is the first look, and a picture whose
        // look will not read is composed again.
        s.db.conn()
            .execute(
                "UPDATE scene SET look = 'round', shot_look = 'x' WHERE position = 0",
                [],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].look(), ShotLook::default());
        assert_eq!(stored.scenes()[0].shot().unwrap().look, None);
        assert!(stored.scenes()[0].needs_shot(AspectRatio::Vertical, &[]));
        // A layout that will not read is none (#320).
        s.db.conn()
            .execute(
                "UPDATE scene SET shot_look = NULL, shot_layout = 'x' WHERE position = 0",
                [],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].shot().unwrap().layout, None);
        s.db.save_scene(&plan, 0).unwrap();

        // A drawn scene again keeps neither the image nor the picture.
        plan.set_scene_kind(0, SceneKind::Drawn, None, &pictures, time(1_800_000_030))
            .unwrap();
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert_eq!(stored.scenes()[0].kind(), SceneKind::Drawn);
        assert_eq!(stored.scenes()[0].shot(), None);

        // A kind this version does not know is a drawn scene, and half a
        // composed picture is no picture.
        s.db.conn()
            .execute("UPDATE scene SET kind = 'hero' WHERE position = 1", [])
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[1].kind(), SceneKind::Drawn);
        s.db.conn()
            .execute(
                "UPDATE scene SET kind = 'end_card', shot_file = 'x.png', shot_aspect = NULL
                 WHERE position = 1",
                [],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[1].kind(), SceneKind::EndCard);
        assert_eq!(stored.scenes()[1].shot(), None);

        // The product in use (#279): its drawing with the product, the
        // checked picture and the checked clip come back.
        plan.set_scene_kind(
            0,
            SceneKind::ProductInUse,
            None,
            &pictures,
            time(1_800_000_040),
        )
        .unwrap();
        let drawn = image(&s, "with-product.png");
        let scene = plan.scene_mut(0, time(1_800_000_041)).unwrap();
        scene.add_drawing(drawn.clone(), None, true);
        if scene.pending().is_some() {
            scene.accept_image().unwrap();
        }
        scene.check_product().unwrap();
        scene.add_clip(clip(&s, "moves.mp4", &drawn));
        scene.accept_clip().unwrap();
        scene.check_product_clip().unwrap();
        scene.add_drawing(image(&s, "waiting.png"), None, true);
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        // The second scene was changed by hand above; only the first is saved.
        assert_eq!(stored.scenes()[0], plan.scenes()[0]);
        let scene = &stored.scenes()[0];
        assert!(scene.product_checked() && scene.clip_checked());
        assert!(scene.pending_product_drawn());
        // A line that will not read holds nothing.
        s.db.conn()
            .execute(
                "UPDATE scene SET product_checks = 'x' WHERE position = 0",
                [],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(!stored.scenes()[0].product_drawn());
    }

    #[test]
    fn drawn_backdrops_list_newest_first_and_are_kept_or_removed() {
        let s = setup();
        let backdrop = |at: u64| ShotBackdropDrawing {
            id: BackdropId::new(),
            project: s.project.id,
            file: format!("backdrop-{at}.png"),
            prompt: "An empty marble counter.".into(),
            provider: Provider::Gemini,
            model: "gemini-image".into(),
            job: Some(JobId::new()),
            drawn_at: time(at),
            kept: false,
        };
        let (first, second) = (backdrop(1_800_000_001), backdrop(1_800_000_002));
        s.db.add_shot_backdrop(&first).unwrap();
        s.db.add_shot_backdrop(&second).unwrap();
        assert_eq!(
            s.db.shot_backdrops(s.project.id).unwrap(),
            [second.clone(), first.clone()]
        );
        s.db.keep_shot_backdrop(first.id).unwrap();
        s.db.remove_shot_backdrop(second.id).unwrap();
        let kept = ShotBackdropDrawing {
            kept: true,
            ..first
        };
        assert_eq!(s.db.shot_backdrops(s.project.id).unwrap(), [kept]);
        assert!(
            s.db.shot_backdrops(VideoProjectId::new())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_plan_of_no_ad_is_stored_as_drawn_scenes() {
        let s = setup();
        let plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let kinds: Vec<String> = {
            let conn = s.db.conn();
            let mut statement = conn
                .prepare("SELECT kind FROM scene ORDER BY position")
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert!(!kinds.is_empty() && kinds.iter().all(|kind| kind == "drawn"));
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(
            stored
                .scenes()
                .iter()
                .all(|scene| scene.kind() == SceneKind::Drawn && scene.product_image().is_none())
        );
    }

    #[test]
    fn saving_one_scene_leaves_the_others() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();

        // Meanwhile the user edits scene 1.
        let mut edited = plan.clone();
        edited
            .scene_mut(1, time(1_800_000_020))
            .unwrap()
            .edit_prompt(ScenePrompt::new("Stars.").unwrap());
        s.db.save_scene(&edited, 1).unwrap();

        plan.scene_mut(0, time(1_800_000_021))
            .unwrap()
            .add_image(image(&s, "one.png"));
        s.db.save_scene(&plan, 0).unwrap();

        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].image().unwrap().file, "one.png");
        assert_eq!(stored.scenes()[1].prompt().as_str(), "Stars.");
        assert_eq!(stored.updated_at, time(1_800_000_021));
        assert!(s.db.save_scene(&plan, 7).is_err());
    }

    fn chat_reply(plan: &ScenePlan, scene: usize, image: GenerationId) -> SceneChatMessage {
        let proposal = bardo_domain::Proposal::new(
            vec![bardo_domain::ChatOption {
                kind: bardo_domain::ChatOptionKind::EditImage,
                instruction: "Make the cup white.".into(),
                prompt: "The engineer, a white cup.".into(),
                motion: String::new(),
            }],
            0,
            image,
        )
        .unwrap();
        SceneChatMessage::reply(
            plan.id,
            scene,
            "Vou deixar a xícara branca.",
            bardo_domain::ChatReply::Proposal(proposal),
            JobId::new(),
            time(1_800_000_021),
        )
    }

    #[test]
    fn a_scene_chat_round_trips_in_order_and_stays_with_its_scene() {
        let s = setup();
        let plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let mut request = SceneChatMessage::request(
            plan.id,
            0,
            bardo_domain::ChatTarget::Image,
            "a xícara branca, por favor",
            time(1_800_000_020),
        )
        .unwrap();
        request.job = Some(JobId::new());
        s.db.save_chat_message(&request).unwrap();
        let mut reply = chat_reply(&plan, 0, GenerationId::new());
        s.db.save_chat_message(&reply).unwrap();
        // Another scene's chat is its own.
        let other = chat_reply(&plan, 1, GenerationId::new());
        s.db.save_chat_message(&other).unwrap();

        assert_eq!(
            s.db.scene_chat(plan.id, 0).unwrap(),
            vec![request.clone(), reply.clone()]
        );
        assert_eq!(s.db.scene_chat(plan.id, 1).unwrap(), vec![other]);

        // What was applied is saved over the reply.
        let job = JobId::new();
        reply.apply(0, job);
        reply.settle(job, bardo_domain::ChatOutcome::Kept);
        s.db.save_chat_message(&reply).unwrap();
        assert_eq!(s.db.chat_message(reply.id).unwrap(), Some(reply.clone()));

        // Saving the plan again (a fit, an edit) keeps the chat.
        s.db.save_scene_plan(&plan).unwrap();
        s.db.save_scene(&plan, 0).unwrap();
        assert_eq!(s.db.scene_chat(plan.id, 0).unwrap().len(), 2);
    }

    #[test]
    fn a_new_plan_takes_the_old_ones_chats_away_and_none_is_saved_for_it() {
        let s = setup();
        let first = plan(&s);
        s.db.save_scene_plan(&first).unwrap();
        let reply = chat_reply(&first, 0, GenerationId::new());
        s.db.save_chat_message(&reply).unwrap();

        let second = plan(&s);
        s.db.save_scene_plan(&second).unwrap();
        assert!(s.db.scene_chat(first.id, 0).unwrap().is_empty());
        assert_eq!(s.db.chat_message(reply.id).unwrap(), None);
        // A late reply for the plan that is gone is let go.
        s.db.save_chat_message(&chat_reply(&first, 0, GenerationId::new()))
            .unwrap();
        assert!(s.db.scene_chat(first.id, 0).unwrap().is_empty());
        assert!(s.db.scene_chat(second.id, 0).unwrap().is_empty());
    }

    #[test]
    fn a_scene_keeps_its_camera_and_the_pictures_its_images_were_drawn_with() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let reference = |job, name: &str, file: &str| DrawnReference {
            job,
            name: name.into(),
            file: file.into(),
        };
        let drawn = vec![
            reference(ClipReferenceJob::Person, "Ana\tthe chef", "cast-1.png"),
            reference(ClipReferenceJob::Place, "the kitchen", "world-2.png"),
        ];
        let scene = plan.scene_mut(0, time(1_800_000_012)).unwrap();
        scene.set_camera(bardo_domain::CameraField::Lens, "35 mm");
        scene.set_camera(bardo_domain::CameraField::Learns, "the pier is empty");
        scene.add_drawing_with(image(&s, "one.png"), None, false, drawn);
        scene.add_drawing_with(
            image(&s, "two.png"),
            None,
            false,
            vec![reference(
                ClipReferenceJob::Object,
                "the cup",
                "world-3.png",
            )],
        );
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        let scene = &stored.scenes()[0];
        assert_eq!(
            scene.camera(),
            &SceneCamera::new("", "35 mm", "", "the pier is empty")
        );
        assert_eq!(
            scene.image_references()[0].name,
            "Ana the chef",
            "a tab is a space"
        );
        assert_eq!(scene.image_references()[1].file, "world-2.png");
        assert_eq!(scene.pending_references()[0].job, ClipReferenceJob::Object);
        // A job this version does not know is left out; the rest reads.
        s.db.conn()
            .execute(
                "UPDATE scene SET image_references = 'pose\tx.png\tX\nplace\tw.png\tW'
                 WHERE position = 0",
                [],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(
            stored.scenes()[0].image_references(),
            [reference(ClipReferenceJob::Place, "W", "w.png")]
        );
        // A whole plan saved again keeps them too.
        s.db.save_scene_plan(&stored).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap(), Some(stored));
    }

    #[test]
    fn a_scene_keeps_its_motion_guide_and_whether_it_is_approved() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let guide = SceneGuide {
            guide: "{\"format\":\"bardo.motion-guide/1\"}".into(),
            renderer: "rust".into(),
            device: "CPU".into(),
            file: "guide-1.mp4".into(),
            sheet: "guide-1-sheet.png".into(),
            check: "fits".into(),
            shape: "landscape".into(),
            length_ms: 4000,
            approved: false,
            job: None,
        };
        let scene = plan.scene_mut(0, time(1_800_000_012)).unwrap();
        scene.set_motion_guide(guide.clone());
        assert!(scene.approve_motion_guide());
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        let kept = stored.scenes()[0].approved_guide().unwrap();
        assert_eq!(kept.file, guide.file);
        assert!(kept.approved);
        assert_eq!(stored.scenes()[1].motion_guide(), None);
        // A whole plan saved again keeps it too.
        s.db.save_scene_plan(&stored).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap(), Some(stored));
    }

    #[test]
    fn a_custom_scene_keeps_its_record_and_one_of_a_newer_bardo_is_left_alone() {
        let s = setup();
        let mut plan = plan(&s);
        let subject = bardo_domain::SceneSubject::new("How the vault door locks").unwrap();
        assert!(
            plan.set_scene_custom(0, Some(&subject), time(1_800_000_012))
                .unwrap()
        );
        s.db.save_scene_plan(&plan).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert_eq!(
            stored.scenes()[0].custom_scene().unwrap().subject(),
            subject.as_str()
        );
        assert_eq!(stored.scenes()[1].custom(), None);

        // One scene saved again keeps it as well.
        s.db.save_scene(&stored, 0).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap(), Some(stored));

        // A newer Bardo's record comes back byte for byte after a save.
        let newer = r#"{"format":99,"in_use":{"clip":{"file":"later.mp4"}},"dream":[1,2]}"#;
        s.db.conn()
            .execute("UPDATE scene SET custom = ?1 WHERE position = 0", [newer])
            .unwrap();
        let read = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(read.scenes()[0].custom_scene().is_none());
        s.db.save_scene_plan(&read).unwrap();
        let kept: String =
            s.db.conn()
                .query_row("SELECT custom FROM scene WHERE position = 0", [], |row| {
                    row.get(0)
                })
                .unwrap();
        assert_eq!(kept, newer);
    }

    /// A job that saves a scene's picture or clip and one that saves its
    /// page may hold copies read at different times: neither writes over
    /// what the other keeps.
    #[test]
    fn a_scene_and_its_custom_record_are_saved_apart() {
        let s = setup();
        let mut plan = plan(&s);
        let at = time(1_800_000_012);
        let subject = bardo_domain::SceneSubject::new("How the vault door locks").unwrap();
        s.db.save_scene_plan(&plan).unwrap();
        let mut older = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(plan.set_scene_custom(0, Some(&subject), at).unwrap());
        s.db.save_custom_scene(&plan, 0).unwrap();

        // The older copy knows nothing of the page's record.
        older
            .scene_mut(0, at)
            .unwrap()
            .add_image(image(&s, "one.png"));
        s.db.save_scene(&older, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(
            stored.scenes()[0].custom_scene().unwrap().subject(),
            subject.as_str()
        );
        assert!(stored.scenes()[0].image().is_some());

        // Nor does the record's own save know of the picture.
        s.db.save_custom_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(stored.scenes()[0].image().is_some());
    }

    /// Nor does a 3D scene's drawing write over the page's record (#735).
    #[test]
    fn a_3d_scene_keeps_its_record_apart_and_one_of_a_newer_bardo_is_left_alone() {
        let s = setup();
        let mut plan = plan(&s);
        let at = time(1_800_000_012);
        let mut older = plan.clone();
        s.db.save_scene_plan(&plan).unwrap();
        assert!(
            plan.change_three_d(
                0,
                bardo_domain::Make::Map,
                |scene| {
                    scene.set_map(bardo_domain::ReliefMap::around(
                        bardo_domain::MapCentre {
                            name: Some("Lisbon".to_owned()),
                            at: bardo_domain::GeoPoint::new(38.72, -9.14).unwrap(),
                        },
                        60,
                    ));
                },
                at
            )
            .is_ok()
        );
        s.db.save_three_d_scene(&plan, 0).unwrap();
        older
            .scene_mut(0, at)
            .unwrap()
            .add_image(image(&s, "one.png"));
        s.db.save_scene(&older, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        let map = stored.scenes()[0].three_d().unwrap().scene().unwrap().map();
        assert_eq!(map.unwrap().width_km, 60);
        assert!(stored.scenes()[0].image().is_some());

        let newer = r#"{"format":99,"clip":{"file":"later.mp4"},"dream":[1,2]}"#;
        s.db.conn()
            .execute("UPDATE scene SET three_d = ?1 WHERE position = 0", [newer])
            .unwrap();
        let read = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(read.scenes()[0].three_d().unwrap().scene().is_none());
        s.db.save_scene_plan(&read).unwrap();
        let kept: String =
            s.db.conn()
                .query_row("SELECT three_d FROM scene WHERE position = 0", [], |row| {
                    row.get(0)
                })
                .unwrap();
        assert_eq!(kept, newer);
    }

    #[test]
    fn a_new_plan_replaces_the_old_one_and_generations_stay() {
        let s = setup();
        let mut first = plan(&s);
        first
            .scene_mut(0, time(1_800_000_012))
            .unwrap()
            .add_image(image(&s, "one.png"));
        s.db.save_scene_plan(&first).unwrap();

        let second = plan(&s);
        s.db.save_scene_plan(&second).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap(), Some(second));
        assert!(
            s.db.save_scene(&first, 0).is_err(),
            "the replaced plan is gone"
        );

        let conn = s.db.conn();
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM scene"), 2);
        assert_eq!(
            count("SELECT COUNT(*) FROM generation"),
            3,
            "both plans' and the image's generations stay for audit"
        );
    }

    #[test]
    fn composed_scenes_round_trip_and_a_newer_composition_is_kept_as_stored() {
        let s = setup();
        let mut plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let now = time(1_800_000_040);
        let composition = bardo_domain::Composition::read(
            r#"{"format":1,"design":"key_number","value":"24.9","unit":"billion km"}"#,
        )
        .unwrap();
        assert!(plan.set_scene_composed(0, Some(composition), now).unwrap());
        plan.add_composed_clip(
            0,
            ComposedClip {
                file: "composed-0.mp4".into(),
                fingerprint: "0123456789abcdef".into(),
                aspect: AspectRatio::Landscape,
                length: Duration::from_millis(4_250),
            },
            now,
        )
        .unwrap();
        s.db.save_scene(&plan, 0).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert!(stored.scenes()[0].is_composed_scene());

        // A whole plan saved reads back the same; drawn again, it keeps both.
        plan.set_scene_drawn(0, now).unwrap();
        s.db.save_scene_plan(&plan).unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored, plan);
        assert!(stored.scenes()[0].composition().is_some());
        assert!(stored.scenes()[0].composed_clip().is_some());

        // A version's marks (#473) read back and are written as they are.
        s.db.conn()
            .execute("UPDATE scene SET composed_marks = 3 WHERE position = 0", [])
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        let both = ComposedMarks {
            source_text: true,
            cues_moved: true,
        };
        assert_eq!(stored.scenes()[0].composed_marks(), both);
        s.db.save_scene(&stored, 0).unwrap();
        s.db.save_scene_plan(&stored).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().unwrap(), stored);

        // Whose composition it is (#474), likewise.
        assert!(!stored.scenes()[0].is_composition_proposed());
        s.db.conn()
            .execute(
                "UPDATE scene SET composition_proposed = 1 WHERE position = 0",
                [],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert!(stored.scenes()[0].is_composition_proposed());
        s.db.save_scene(&stored, 0).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().unwrap(), stored);
        s.db.save_scene_plan(&stored).unwrap();
        assert_eq!(s.db.scene_plan(s.project.id).unwrap().unwrap(), stored);

        // A newer Bardo's composition is read as it is and never rewritten.
        let newer = r#"{"format":4,"design":"map","regions":["a"]}"#;
        s.db.conn()
            .execute(
                "UPDATE scene SET kind = 'composed', composition = ?1 WHERE position = 0",
                [newer],
            )
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        let scene = &stored.scenes()[0];
        assert!(scene.is_composed_scene());
        assert!(scene.composition().unwrap().is_newer());
        s.db.save_scene_plan(&stored).unwrap();
        let text: String =
            s.db.conn()
                .query_row(
                    "SELECT composition FROM scene WHERE position = 0",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
        assert_eq!(text, newer);

        // A composed scene with no composition reads as drawn.
        s.db.conn()
            .execute("UPDATE scene SET composition = NULL WHERE position = 0", [])
            .unwrap();
        let stored = s.db.scene_plan(s.project.id).unwrap().unwrap();
        assert_eq!(stored.scenes()[0].kind(), SceneKind::Drawn);
    }

    #[test]
    fn a_videos_pinned_graphics_are_kept_until_dropped() {
        use bardo_domain::{Graphics, PinnedGraphicsRepository, STARTING_GRAPHICS};
        let s = setup();
        let video = s.project.id;
        assert_eq!(s.db.pinned_graphics(video).unwrap(), None);
        s.db.pin_graphics(video, &STARTING_GRAPHICS[2].graphics)
            .unwrap();
        s.db.pin_graphics(video, &STARTING_GRAPHICS[4].graphics)
            .unwrap();
        assert_eq!(
            s.db.pinned_graphics(video).unwrap(),
            Some(STARTING_GRAPHICS[4].graphics)
        );
        s.db.conn()
            .execute("UPDATE pinned_graphics SET graphics = 'later'", [])
            .unwrap();
        assert_eq!(
            s.db.pinned_graphics(video).unwrap(),
            None,
            "unreadable: none"
        );
        s.db.pin_graphics(video, &Graphics::default()).unwrap();
        s.db.unpin_graphics(video).unwrap();
        assert_eq!(s.db.pinned_graphics(video).unwrap(), None);
    }

    #[test]
    fn the_migration_pins_the_videos_already_out_with_a_composed_scene() {
        use bardo_domain::{ChannelRepository, PinnedGraphicsRepository};
        let migration = include_str!("../migrations/0149_channel_graphics.sql");
        let from = migration.find("INSERT INTO pinned_graphics").unwrap();
        let to = migration.find("ALTER TABLE render").unwrap();
        let pin = &migration[from..to];
        let s = setup();
        let plan = plan(&s);
        s.db.save_scene_plan(&plan).unwrap();
        let video = s.project.id;
        let run = |sql: &str| s.db.conn().execute_batch(sql).unwrap();
        run(pin);
        assert_eq!(s.db.pinned_graphics(video).unwrap(), None, "not out");
        run(&format!(
            "INSERT INTO export (project_id, network, profile_id, account_id, package,
                                 video_file, render_id, post, exported_at)
             VALUES ('{video}', 'youtube', '{}', 'a', 'p', 'v.mp4', 'r', '', 1);",
            s.project.owner
        ));
        run(pin);
        assert_eq!(
            s.db.pinned_graphics(video).unwrap(),
            None,
            "no composed scene"
        );
        run("UPDATE scene SET kind = 'composed', composed_file = 'c.mp4' WHERE position = 0;");
        run(pin);
        let channel = s.db.get(s.project.channel.unwrap()).unwrap().unwrap();
        assert_eq!(
            s.db.pinned_graphics(video).unwrap(),
            Some(channel.details.graphics())
        );
        // A file already rendered was made in those of today.
        let backfill = &migration[migration.find("UPDATE render").unwrap()..];
        run(&format!(
            "INSERT INTO render (id, project_id, profile_id, account_id, network, aspect,
                                 resolution, codec, bitrate_kbps, max_duration_secs,
                                 loudness_tenths, file, encoder, duration_ns, size_bytes,
                                 cut, rendered_at)
             VALUES ('r', '{video}', '{}', 'a', 'youtube', '9:16', 1080, 'h264', 8000, 60,
                     -140, 'v.mp4', 'e', 1, 1, 'c', 1);",
            s.project.owner
        ));
        run(backfill);
        let made: Option<String> =
            s.db.conn()
                .query_row("SELECT graphics FROM render", [], |row| row.get(0))
                .unwrap();
        assert_eq!(made, Some(channel.details.graphics().to_json()));
        // Once: a copy already kept stays.
        run("UPDATE channel SET graphics = '';");
        run(pin);
        assert_eq!(
            s.db.pinned_graphics(video).unwrap(),
            Some(channel.details.graphics())
        );
    }
}
