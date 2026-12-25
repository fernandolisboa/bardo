use std::time::Duration;

use bardo_domain::{
    AspectRatio, AudioLane, Caption, CaptionHighlight, CaptionStyle, CaptionTranslation,
    CommentaryExcerptId, CropPosition, CutBasis, Decibels, Ducking, ExcerptMix, ExcerptSound,
    Finish, Framing, HighlightPieceId, LaneMix, Mix, Motion, NarrationId, Pane, PartPlace, Picture,
    ProfileId, RepositoryError, SavedAudioItem, SavedCaptions, SavedTimeline, SavedVideoItem,
    ScenePlanId, ShotWindow, ShotWindows, Split, TimelineRepository, Touches, Transition,
    TransitionKind, TwoKind, TwoWindows, VideoProjectId,
};
use rusqlite::{OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

#[derive(Debug, thiserror::Error)]
#[error("stored timeline is invalid: {0}")]
struct InvalidRow(String);

pub(crate) fn invalid(detail: impl Into<String>) -> RepositoryError {
    boxed(InvalidRow(detail.into()))
}

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

pub(crate) fn nanos(duration: Duration) -> Result<i64, RepositoryError> {
    i64::try_from(duration.as_nanos()).map_err(boxed)
}

pub(crate) fn duration(nanos: i64) -> Result<Duration, RepositoryError> {
    u64::try_from(nanos)
        .map(Duration::from_nanos)
        .map_err(boxed)
}

const VIDEO: &str = "video";

pub(crate) fn lane_name(lane: AudioLane) -> &'static str {
    match lane {
        AudioLane::Narration => "narration",
        AudioLane::Music => "music",
        AudioLane::Sfx => "sfx",
    }
}

pub(crate) fn lane_named(name: &str) -> Result<AudioLane, RepositoryError> {
    AudioLane::ALL
        .into_iter()
        .find(|lane| lane_name(*lane) == name)
        .ok_or_else(|| invalid(format!("an audio lane named {name}")))
}

const CROP: &str = "crop";
const FIT: &str = "fit";
const BLUR: &str = "blur";
const FOLLOW: &str = "follow";

/// A framing as stored: its kind and, for a crop, its position.
pub(crate) fn framing_columns(framing: Framing) -> (&'static str, u16, u16) {
    let centred = |kind| (kind, CropPosition::CENTER.x(), CropPosition::CENTER.y());
    match framing {
        Framing::Crop(position) => (CROP, position.x(), position.y()),
        Framing::Fit => centred(FIT),
        Framing::Blur => centred(BLUR),
        Framing::Follow => centred(FOLLOW),
    }
}

pub(crate) fn framing(kind: &str, x: i64, y: i64) -> Result<Framing, RepositoryError> {
    let step = |value: i64| u16::try_from(value).map_err(boxed);
    match kind {
        CROP => Ok(Framing::Crop(CropPosition::new(step(x)?, step(y)?))),
        FIT => Ok(Framing::Fit),
        BLUR => Ok(Framing::Blur),
        FOLLOW => Ok(Framing::Follow),
        other => Err(invalid(format!("a framing named {other}"))),
    }
}

/// A pick for a shot as stored: when the shot starts, what kind of pick it
/// is, and its numbers.
type PickRow = (i64, String, Vec<u16>);

const FACE: &str = "face";
const AT: &str = "at";
const SPEAKER: &str = "speaker";
const PEOPLE: &str = "people";
const CAMERA: &str = "camera";

/// A window of two as stored: what it shows, and two numbers of it, a third
/// for its size.
fn pane_numbers(pane: Pane) -> Result<[u16; 4], RepositoryError> {
    Ok(match pane {
        Pane::Face(face) => [0, u16::try_from(face).map_err(boxed)?, 0, 0],
        Pane::Camera => [1, 0, 0, 0],
        Pane::Screen => [2, 0, 0, 0],
        Pane::Whole => [3, 0, 0, 0],
        Pane::At { position, size } => [4, position.x(), position.y(), size],
    })
}

fn pane(numbers: &[u16]) -> Option<Pane> {
    Some(match *numbers {
        [0, face, _, _] => Pane::Face(usize::from(face)),
        [1, ..] => Pane::Camera,
        [2, ..] => Pane::Screen,
        [3, ..] => Pane::Whole,
        [4, x, y, size] => Pane::At {
            position: CropPosition::new(x, y),
            size,
        },
        _ => return None,
    })
}

/// The windows of a shot in two: how it is split, then each of them.
fn two_windows(kind: TwoKind, numbers: &[u16]) -> Option<ShotWindow> {
    let (split, panes) = numbers.split_first()?;
    let (top, bottom) = panes.split_at_checked(4)?;
    Some(ShotWindow::Two(TwoWindows {
        kind,
        top: pane(top)?,
        bottom: pane(bottom)?,
        split: Split::new(u8::try_from(*split).ok()?),
    }))
}

fn shot_windows_column(windows: &ShotWindows) -> Result<String, RepositoryError> {
    let rows = windows
        .iter()
        .map(|(shot, window)| {
            Ok(match window {
                ShotWindow::Face(face) => (
                    nanos(*shot)?,
                    FACE.to_owned(),
                    vec![u16::try_from(*face).map_err(boxed)?],
                ),
                ShotWindow::At(position) => (
                    nanos(*shot)?,
                    AT.to_owned(),
                    vec![position.x(), position.y()],
                ),
                ShotWindow::Speaker => (nanos(*shot)?, SPEAKER.to_owned(), Vec::new()),
                ShotWindow::Two(two) => {
                    let kind = match two.kind {
                        TwoKind::People => PEOPLE,
                        TwoKind::Camera => CAMERA,
                    };
                    let mut numbers = vec![u16::from(two.split.percent())];
                    numbers.extend(pane_numbers(two.top)?);
                    numbers.extend(pane_numbers(two.bottom)?);
                    (nanos(*shot)?, kind.to_owned(), numbers)
                }
            })
        })
        .collect::<Result<Vec<PickRow>, RepositoryError>>()?;
    serde_json::to_string(&rows).map_err(boxed)
}

fn shot_windows(column: &str) -> Result<ShotWindows, RepositoryError> {
    serde_json::from_str::<Vec<PickRow>>(column)
        .map_err(boxed)?
        .into_iter()
        .map(
            |(shot, kind, numbers)| match (kind.as_str(), &numbers[..]) {
                (FACE, [face]) => Ok((duration(shot)?, ShotWindow::Face(usize::from(*face)))),
                (AT, [x, y]) => Ok((duration(shot)?, ShotWindow::At(CropPosition::new(*x, *y)))),
                (SPEAKER, []) => Ok((duration(shot)?, ShotWindow::Speaker)),
                (PEOPLE | CAMERA, numbers) => {
                    let of = match kind == PEOPLE {
                        true => TwoKind::People,
                        false => TwoKind::Camera,
                    };
                    let two = two_windows(of, numbers)
                        .ok_or_else(|| invalid(format!("two windows {numbers:?}")))?;
                    Ok((duration(shot)?, two))
                }
                _ => Err(invalid(format!("a shot's window named {kind}"))),
            },
        )
        .collect()
}

/// A transition as stored: its kind and length in frames, both NULL for a
/// cut.
pub(crate) fn transition_columns(
    transition: Option<Transition>,
) -> (Option<&'static str>, Option<u32>) {
    match transition {
        Some(transition) => (Some(transition.kind.code()), Some(transition.frames())),
        None => (None, None),
    }
}

pub(crate) fn transition(
    kind: Option<String>,
    frames: Option<i64>,
) -> Result<Option<Transition>, RepositoryError> {
    match (kind, frames) {
        (Some(kind), Some(frames)) => Ok(Some(Transition::new(
            kind.parse::<TransitionKind>().map_err(boxed)?,
            u32::try_from(frames).map_err(boxed)?,
        ))),
        (None, None) => Ok(None),
        _ => Err(invalid("a transition without its kind or length")),
    }
}

/// A motion as stored: its kind and strength, both NULL for none, and
/// whether it has depth.
pub(crate) fn motion_columns(
    motion: Option<Motion>,
) -> (Option<&'static str>, Option<&'static str>, bool) {
    match motion {
        Some(motion) => (
            Some(motion.kind.code()),
            Some(motion.strength.code()),
            motion.depth,
        ),
        None => (None, None, false),
    }
}

pub(crate) fn motion(
    kind: Option<String>,
    strength: Option<String>,
    depth: bool,
) -> Result<Option<Motion>, RepositoryError> {
    match (kind, strength) {
        (Some(kind), Some(strength)) => Ok(Some(
            Motion::new(
                kind.parse().map_err(boxed)?,
                strength.parse().map_err(boxed)?,
            )
            .with_depth(depth),
        )),
        (None, None) => Ok(None),
        _ => Err(invalid("a motion without its kind or strength")),
    }
}

pub(crate) fn tenths(value: i64) -> Result<Decibels, RepositoryError> {
    i16::try_from(value)
        .map(Decibels::from_tenths)
        .map_err(boxed)
}

/// An item row as stored.
struct ItemRow {
    track: String,
    scene: Option<i64>,
    file: Option<String>,
    start: i64,
    at: i64,
    duration: i64,
    fade_in: i64,
    fade_out: i64,
    framing: String,
    crop_x: i64,
    crop_y: i64,
    transition: Option<String>,
    transition_frames: Option<i64>,
    motion: Option<String>,
    motion_strength: Option<String>,
    motion_depth: bool,
    kept_as_is: bool,
    piece: bool,
    part: Option<String>,
    excerpt: Option<String>,
    excerpt_sound: bool,
    excerpt_gain: i64,
}

/// What a cut was made on, as stored: a plan with its narration, or a
/// piece.
fn basis(
    plan: Option<String>,
    narration: Option<String>,
    piece: Option<String>,
) -> Result<CutBasis, RepositoryError> {
    match (plan, narration, piece) {
        (Some(plan), Some(narration), None) => Ok(CutBasis::Plan {
            scene_plan: ScenePlanId::from(uuid(&plan)?),
            narration: NarrationId::from(uuid(&narration)?),
        }),
        (None, None, Some(piece)) => Ok(CutBasis::Highlight {
            piece: HighlightPieceId::from(uuid(&piece)?),
        }),
        _ => Err(invalid("a cut made on nothing it can be told")),
    }
}

impl TimelineRepository for Database {
    fn saved_timeline(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<SavedTimeline>, RepositoryError> {
        let conn = self.conn();
        let project_id = project.to_string();
        let head = conn
            .query_row(
                "SELECT profile_id, scene_plan_id, narration_id, updated_at, duck_music,
                        duck_depth_tenths, has_captions, captions_shown, caption_style, aspect,
                        caption_highlight, finish, piece_id, shot_windows, touches,
                        parts, caption_translation, excerpts_muted, excerpts_gain_tenths
                 FROM timeline WHERE project_id = ?1",
                [&project_id],
                |row| {
                    Ok((
                        (
                            row.get::<_, String>(0)?,
                            (row.get(1)?, row.get(2)?, row.get(12)?),
                            row.get::<_, i64>(3)?,
                        ),
                        (row.get::<_, bool>(4)?, row.get::<_, i64>(5)?),
                        (row.get::<_, bool>(17)?, row.get::<_, i64>(18)?),
                        (
                            row.get::<_, bool>(6)?,
                            row.get::<_, bool>(7)?,
                            row.get::<_, String>(8)?,
                            row.get::<_, String>(10)?,
                            row.get::<_, Option<String>>(16)?,
                        ),
                        row.get::<_, String>(9)?,
                        (
                            row.get::<_, String>(11)?,
                            row.get::<_, String>(13)?,
                            row.get::<_, String>(14)?,
                            row.get::<_, String>(15)?,
                        ),
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((
            (owner, (plan, narration, piece), updated_at),
            (duck, depth),
            (excerpts_muted, excerpts_gain),
            (has_captions, captions_shown, caption_style, caption_highlight, translation),
            aspect,
            (finish, windows, touches, parts),
        )) = head
        else {
            return Ok(None);
        };
        let mut mix = Mix::default();
        mix.ducking = Ducking {
            on: duck,
            depth: tenths(depth)?,
        };
        mix.excerpts = ExcerptMix {
            gain: tenths(excerpts_gain)?,
            muted: excerpts_muted,
        };
        let mut lanes = conn
            .prepare(
                "SELECT lane, gain_tenths, muted, solo FROM timeline_lane WHERE project_id = ?1",
            )
            .map_err(boxed)?;
        let lanes = lanes
            .query_map([&project_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, bool>(3)?,
                ))
            })
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        for (lane, gain, muted, solo) in lanes {
            mix.set_lane(
                lane_named(&lane)?,
                LaneMix {
                    gain: tenths(gain)?,
                    muted,
                    solo,
                },
            );
        }
        let mut statement = conn
            .prepare(
                "SELECT track, scene, file, start_ns, at_ns, duration_ns, fade_in_ns, fade_out_ns,
                        framing, crop_x, crop_y, transition, transition_frames, motion,
                        motion_strength, kept_as_is, piece, part, motion_depth, excerpt_id,
                        excerpt_sound, excerpt_gain_tenths
                 FROM timeline_item
                 WHERE project_id = ?1 ORDER BY track, position",
            )
            .map_err(boxed)?;
        let rows = statement
            .query_map([&project_id], |row| {
                Ok(ItemRow {
                    track: row.get(0)?,
                    scene: row.get(1)?,
                    file: row.get(2)?,
                    start: row.get(3)?,
                    at: row.get(4)?,
                    duration: row.get(5)?,
                    fade_in: row.get(6)?,
                    fade_out: row.get(7)?,
                    framing: row.get(8)?,
                    crop_x: row.get(9)?,
                    crop_y: row.get(10)?,
                    transition: row.get(11)?,
                    transition_frames: row.get(12)?,
                    motion: row.get(13)?,
                    motion_strength: row.get(14)?,
                    motion_depth: row.get(18)?,
                    kept_as_is: row.get(15)?,
                    piece: row.get(16)?,
                    part: row.get(17)?,
                    excerpt: row.get(19)?,
                    excerpt_sound: row.get(20)?,
                    excerpt_gain: row.get(21)?,
                })
            })
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        let captions = if has_captions {
            let mut statement = conn
                .prepare(
                    "SELECT text, start_ns, end_ns, translation FROM timeline_caption
                     WHERE project_id = ?1 ORDER BY position",
                )
                .map_err(boxed)?;
            let rows = statement
                .query_map([&project_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(boxed)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(boxed)?;
            let lines = rows
                .into_iter()
                .map(|(text, start, end, translation)| {
                    Ok(Caption {
                        text,
                        translation,
                        start: duration(start)?,
                        end: duration(end)?,
                    })
                })
                .collect::<Result<Vec<_>, RepositoryError>>()?;
            Some(SavedCaptions {
                lines,
                shown: captions_shown,
                style: caption_style.parse::<CaptionStyle>().map_err(boxed)?,
                highlight: caption_highlight
                    .parse::<CaptionHighlight>()
                    .map_err(boxed)?,
                translation: translation
                    .as_deref()
                    .and_then(CaptionTranslation::from_json),
            })
        } else {
            None
        };
        let mut saved = SavedTimeline {
            project,
            owner: ProfileId::from(uuid(&owner)?),
            basis: basis(plan, narration, piece)?,
            video: Vec::new(),
            narration_items: Vec::new(),
            music_items: Vec::new(),
            sfx_items: Vec::new(),
            mix,
            captions,
            aspect: aspect.parse::<AspectRatio>().map_err(boxed)?,
            // A finish of a newer Bardo grades nothing.
            finish: Finish::from_code(&finish).unwrap_or_default(),
            windows: shot_windows(&windows)?,
            touches: Touches::from_json(&touches),
            parts: serde_json::from_str(&parts).map_err(boxed)?,
            updated_at: from_unix_millis(updated_at),
        };
        for row in rows {
            let picture = match (row.track.as_str(), row.scene, &row.file) {
                (VIDEO, None, None) if row.piece => Some(match &row.part {
                    Some(part) => Picture::Narrated(
                        PartPlace::from_code(part)
                            .ok_or_else(|| invalid("a video item of an unknown part"))?,
                    ),
                    None => Picture::Piece,
                }),
                (VIDEO, Some(scene), None) => {
                    Some(Picture::Scene(usize::try_from(scene).map_err(boxed)?))
                }
                (VIDEO, None, Some(file)) => Some(Picture::Footage(file.clone())),
                (VIDEO, ..) => return Err(invalid("a video item of no scene or file")),
                _ => None,
            };
            if let Some(picture) = picture {
                saved.video.push(SavedVideoItem {
                    picture,
                    start: duration(row.start)?,
                    duration: duration(row.duration)?,
                    framing: framing(&row.framing, row.crop_x, row.crop_y)?,
                    transition: transition(row.transition, row.transition_frames)?,
                    motion: motion(row.motion, row.motion_strength, row.motion_depth)?,
                    kept_as_is: row.kept_as_is,
                    excerpt: (row.excerpt.as_deref())
                        .map(uuid)
                        .transpose()?
                        .map(CommentaryExcerptId::from),
                    sound: ExcerptSound {
                        on: row.excerpt_sound,
                        gain: tenths(row.excerpt_gain)?,
                    },
                });
                continue;
            }
            let (Some(file), None) = (row.file, row.scene) else {
                return Err(invalid(format!(
                    "an item of track {} with no file",
                    row.track
                )));
            };
            let item = SavedAudioItem {
                file,
                start: duration(row.start)?,
                at: duration(row.at)?,
                duration: duration(row.duration)?,
                fade_in: duration(row.fade_in)?,
                fade_out: duration(row.fade_out)?,
            };
            match lane_named(&row.track)? {
                AudioLane::Narration => saved.narration_items.push(item),
                AudioLane::Music => saved.music_items.push(item),
                AudioLane::Sfx => saved.sfx_items.push(item),
            }
        }
        Ok(Some(saved))
    }

    fn save_timeline(&self, timeline: &SavedTimeline) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        write_timeline(&tx, timeline)?;
        tx.commit().map_err(boxed)
    }
}

/// Makes `timeline` its project's saved cut, inside `tx`.
pub(crate) fn write_timeline(
    tx: &Transaction<'_>,
    timeline: &SavedTimeline,
) -> Result<(), RepositoryError> {
    let project = timeline.project.to_string();
    // Its items go with it (ON DELETE CASCADE).
    tx.execute("DELETE FROM timeline WHERE project_id = ?1", [&project])
        .map_err(boxed)?;
    tx.execute(
        "INSERT INTO timeline (project_id, profile_id, scene_plan_id, narration_id, updated_at,
                               duck_music, duck_depth_tenths, has_captions, captions_shown,
                               caption_style, aspect, caption_highlight, finish, piece_id,
                               shot_windows, touches, parts, caption_translation, excerpts_muted,
                               excerpts_gain_tenths)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                 ?17, ?18, ?19, ?20)",
        params![
            project,
            timeline.owner.to_string(),
            timeline.basis.scene_plan().map(|plan| plan.to_string()),
            timeline
                .basis
                .narration()
                .map(|narration| narration.to_string()),
            to_unix_millis(timeline.updated_at),
            timeline.mix.ducking.on,
            timeline.mix.ducking.depth.tenths(),
            timeline.captions.is_some(),
            timeline
                .captions
                .as_ref()
                .is_none_or(|captions| captions.shown),
            timeline
                .captions
                .as_ref()
                .map_or(CaptionStyle::default(), |captions| captions.style)
                .code(),
            timeline.aspect.code(),
            timeline
                .captions
                .as_ref()
                .map_or(CaptionHighlight::Off, |captions| captions.highlight)
                .code(),
            timeline.finish.code(),
            match timeline.basis {
                CutBasis::Plan { .. } => None,
                CutBasis::Highlight { piece } => Some(piece.to_string()),
            },
            shot_windows_column(&timeline.windows)?,
            timeline.touches.to_json(),
            serde_json::to_string(&timeline.parts).map_err(boxed)?,
            (timeline.captions.as_ref())
                .and_then(|captions| captions.translation.as_ref())
                .map(CaptionTranslation::to_json),
            timeline.mix.excerpts.muted,
            timeline.mix.excerpts.gain.tenths(),
        ],
    )
    .map_err(boxed)?;
    if let Some(captions) = &timeline.captions {
        let mut insert = tx
            .prepare(
                "INSERT INTO timeline_caption (project_id, position, text, start_ns, end_ns,
                                               translation)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(boxed)?;
        for (position, caption) in captions.lines.iter().enumerate() {
            insert
                .execute(params![
                    project,
                    i64::try_from(position).map_err(boxed)?,
                    caption.text,
                    nanos(caption.start)?,
                    nanos(caption.end)?,
                    caption.translation,
                ])
                .map_err(boxed)?;
        }
    }
    for lane in AudioLane::ALL {
        let mix = timeline.mix.lane(lane);
        tx.execute(
            "INSERT INTO timeline_lane (project_id, lane, gain_tenths, muted, solo)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                project,
                lane_name(lane),
                mix.gain.tenths(),
                mix.muted,
                mix.solo
            ],
        )
        .map_err(boxed)?;
    }
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO timeline_item
                     (project_id, track, position, scene, file, start_ns, at_ns, duration_ns,
                      fade_in_ns, fade_out_ns, framing, crop_x, crop_y, transition,
                      transition_frames, motion, motion_strength, kept_as_is, piece, part,
                      motion_depth, excerpt_id, excerpt_sound, excerpt_gain_tenths)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                         ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
            )
            .map_err(boxed)?;
        let mut at = Duration::ZERO;
        for (position, item) in timeline.video.iter().enumerate() {
            let (framing, crop_x, crop_y) = framing_columns(item.framing);
            let (transition, transition_frames) = transition_columns(item.transition);
            let (motion, motion_strength, motion_depth) = motion_columns(item.motion);
            let (scene, file) = match &item.picture {
                Picture::Scene(scene) => (Some(i64::try_from(*scene).map_err(boxed)?), None),
                Picture::Footage(file) => (None, Some(file)),
                Picture::Piece | Picture::Narrated(_) => (None, None),
            };
            insert
                .execute(params![
                    project,
                    VIDEO,
                    i64::try_from(position).map_err(boxed)?,
                    scene,
                    file,
                    nanos(item.start)?,
                    nanos(at)?,
                    nanos(item.duration)?,
                    0i64,
                    0i64,
                    framing,
                    crop_x,
                    crop_y,
                    transition,
                    transition_frames,
                    motion,
                    motion_strength,
                    item.kept_as_is,
                    matches!(item.picture, Picture::Piece | Picture::Narrated(_)),
                    match item.picture {
                        Picture::Narrated(place) => Some(place.code()),
                        _ => None,
                    },
                    motion_depth,
                    item.excerpt.map(|excerpt| excerpt.to_string()),
                    item.sound.on,
                    item.sound.gain.tenths(),
                ])
                .map_err(boxed)?;
            at += item.duration;
        }
        let audio = [
            (AudioLane::Narration, &timeline.narration_items),
            (AudioLane::Music, &timeline.music_items),
            (AudioLane::Sfx, &timeline.sfx_items),
        ];
        for (lane, item, position) in audio.into_iter().flat_map(|(lane, items)| {
            items
                .iter()
                .enumerate()
                .map(move |(position, item)| (lane, item, position))
        }) {
            insert
                .execute(params![
                    project,
                    lane_name(lane),
                    i64::try_from(position).map_err(boxed)?,
                    None::<i64>,
                    Some(&item.file),
                    nanos(item.start)?,
                    nanos(item.at)?,
                    nanos(item.duration)?,
                    nanos(item.fade_in)?,
                    nanos(item.fade_out)?,
                    CROP,
                    CropPosition::CENTER.x(),
                    CropPosition::CENTER.y(),
                    None::<&str>,
                    None::<u32>,
                    None::<&str>,
                    None::<&str>,
                    false,
                    false,
                    None::<&str>,
                    false,
                    None::<&str>,
                    false,
                    0i64,
                ])
                .map_err(boxed)?;
        }
    }
    crate::commentary::follow_cut(tx, timeline)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        Channel, ChannelDetails, ChannelDraft, ChannelRepository, Niche, ProfileRepository, Theme,
        ThemeIdea, ThemeRepository, UiLanguage, UserProfile, VideoProject,
    };

    use super::*;

    fn time(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    pub(crate) fn project(db: &Database) -> VideoProject {
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(db, &profile).unwrap();
        let details = ChannelDetails::validate(ChannelDraft {
            name: "Space Archives".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
        let channel = Channel::new(
            profile.id,
            crate::project::test_project(db, profile.id),
            details,
        );
        ChannelRepository::save(db, &channel).unwrap();
        let mut theme = Theme::suggested(
            profile.id,
            channel.id,
            Niche::new("space history").unwrap(),
            ThemeIdea::new("The lost probe", "").unwrap(),
            time(1_800_000_000_000),
            0,
            None,
        );
        db.save_themes(std::slice::from_ref(&theme)).unwrap();
        let project = theme.approve(time(1_800_000_001_000)).unwrap();
        db.start_project(&theme, &project).unwrap();
        project
    }

    fn cut(project: &VideoProject) -> SavedTimeline {
        SavedTimeline {
            project: project.id,
            owner: project.owner,
            basis: CutBasis::Plan {
                scene_plan: ScenePlanId::new(),
                narration: NarrationId::new(),
            },
            video: vec![
                SavedVideoItem {
                    picture: Picture::Scene(2),
                    start: Duration::from_nanos(1_500_000_001),
                    duration: Duration::from_nanos(966_666_666),
                    framing: Framing::Crop(CropPosition::new(125, 1_000)),
                    transition: Some(Transition::new(TransitionKind::FadeBlack, 21)),
                    motion: Some(
                        Motion::new(
                            bardo_domain::MotionKind::PanDown,
                            bardo_domain::MotionStrength::Strong,
                        )
                        .with_depth(true),
                    ),
                    kept_as_is: false,
                    excerpt: None,
                    sound: ExcerptSound::default(),
                },
                SavedVideoItem {
                    picture: Picture::Footage("media-walk.mov".into()),
                    start: Duration::from_millis(250),
                    duration: Duration::from_secs(1),
                    framing: Framing::Crop(CropPosition::new(500, 0)),
                    transition: Some(Transition::new(TransitionKind::SlideUp, 9)),
                    motion: None,
                    kept_as_is: true,
                    excerpt: None,
                    sound: ExcerptSound::default(),
                },
                SavedVideoItem {
                    picture: Picture::Scene(0),
                    start: Duration::ZERO,
                    duration: Duration::from_secs(2),
                    framing: Framing::Fit,
                    transition: None,
                    motion: Some(Motion::new(
                        bardo_domain::MotionKind::ZoomIn,
                        bardo_domain::MotionStrength::Subtle,
                    )),
                    kept_as_is: false,
                    excerpt: None,
                    sound: ExcerptSound::default(),
                },
            ],
            narration_items: vec![
                SavedAudioItem {
                    file: "narration-1.mp3".into(),
                    start: Duration::ZERO,
                    at: Duration::ZERO,
                    duration: Duration::from_millis(1_000),
                    fade_in: Duration::from_nanos(266_666_666),
                    fade_out: Duration::ZERO,
                },
                SavedAudioItem {
                    file: "narration-1.mp3".into(),
                    start: Duration::from_millis(1_400),
                    at: Duration::from_nanos(1_033_333_333),
                    duration: Duration::from_millis(2_123),
                    fade_in: Duration::ZERO,
                    fade_out: Duration::from_millis(500),
                },
            ],
            music_items: vec![SavedAudioItem {
                file: "media-bed.mp3".into(),
                start: Duration::from_secs(4),
                at: Duration::from_millis(200),
                duration: Duration::from_secs(3),
                fade_in: Duration::from_secs(1),
                fade_out: Duration::from_secs(2),
            }],
            sfx_items: vec![
                SavedAudioItem {
                    file: "media-boom.wav".into(),
                    start: Duration::ZERO,
                    at: Duration::from_millis(900),
                    duration: Duration::from_millis(700),
                    fade_in: Duration::ZERO,
                    fade_out: Duration::ZERO,
                },
                SavedAudioItem {
                    file: "media-boom.wav".into(),
                    start: Duration::ZERO,
                    at: Duration::from_millis(2_900),
                    duration: Duration::from_millis(700),
                    fade_in: Duration::ZERO,
                    fade_out: Duration::from_millis(100),
                },
            ],
            mix: {
                let mut mix = Mix::default();
                mix.set_lane(
                    AudioLane::Music,
                    LaneMix {
                        gain: Decibels::from_tenths(-65),
                        muted: false,
                        solo: true,
                    },
                );
                mix.set_lane(
                    AudioLane::Narration,
                    LaneMix {
                        gain: Decibels::from_tenths(15),
                        muted: true,
                        solo: false,
                    },
                );
                mix.ducking = Ducking {
                    on: false,
                    depth: Decibels::from_tenths(185),
                };
                mix.excerpts = ExcerptMix {
                    gain: Decibels::from_tenths(-25),
                    muted: true,
                };
                mix
            },
            captions: Some(SavedCaptions {
                lines: vec![
                    Caption {
                        text: "The probe went quiet.".into(),
                        translation: Some("A sonda se calou.".into()),
                        start: Duration::from_nanos(120_000_001),
                        end: Duration::from_millis(1_400),
                    },
                    Caption {
                        text: "Nobody knows why — até hoje.".into(),
                        translation: None,
                        start: Duration::from_millis(1_500),
                        end: Duration::from_millis(3_000),
                    },
                ],
                shown: false,
                style: CaptionStyle::Punch,
                highlight: CaptionHighlight::Orange,
                translation: Some(CaptionTranslation {
                    language: bardo_domain::ContentLanguage::Portuguese,
                    shown: bardo_domain::TranslationShown::Under,
                    opening: Some(bardo_domain::TranslatedText {
                        source: "The probe".into(),
                        text: "A sonda".into(),
                    }),
                }),
            }),
            aspect: AspectRatio::Vertical,
            finish: Finish::Cinematic,
            windows: ShotWindows::from([
                (Duration::ZERO, ShotWindow::Face(2)),
                (
                    Duration::from_nanos(4_033_333_333),
                    ShotWindow::At(CropPosition::new(125, 500)),
                ),
                (Duration::from_secs(9), ShotWindow::Speaker),
                (
                    Duration::from_secs(12),
                    ShotWindow::Two(TwoWindows::people(1, 0)),
                ),
                (
                    Duration::from_secs(20),
                    ShotWindow::Two(TwoWindows {
                        top: Pane::At {
                            position: CropPosition::new(1_000, 875),
                            size: 240,
                        },
                        split: Split::new(35),
                        ..TwoWindows::CAMERA
                    }),
                ),
                (
                    Duration::from_secs(30),
                    ShotWindow::Two(TwoWindows {
                        bottom: Pane::Whole,
                        ..TwoWindows::CAMERA
                    }),
                ),
            ]),
            touches: Touches {
                line: "Nobody knew".into(),
                end_card: true,
                masked: Some(vec!["damn".into()]),
                ..Touches::default()
            },
            parts: Vec::new(),
            updated_at: time(1_800_000_002_000),
        }
    }

    #[test]
    fn a_project_never_edited_has_no_saved_timeline() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        assert_eq!(db.saved_timeline(project.id).unwrap(), None);
    }

    #[test]
    fn a_saved_timeline_round_trips_to_the_nanosecond() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let saved = cut(&project);
        db.save_timeline(&saved).unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn a_highlights_cut_round_trips_on_its_piece() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let piece = HighlightPieceId::new();
        let mut saved = cut(&project);
        saved.basis = CutBasis::Highlight { piece };
        saved.narration_items.clear();
        saved.video[0].picture = Picture::Piece;
        saved.video[2].picture = Picture::Narrated(PartPlace::Closing);
        saved.parts = vec![(PartPlace::Closing, "narrated-closing-1.mp3".into())];
        db.save_timeline(&saved).unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));

        // A cut is made on one thing, and an item shows one.
        let conn = db.conn();
        for broken in [
            "UPDATE timeline SET scene_plan_id = 'p', narration_id = 'n'",
            "UPDATE timeline SET piece_id = NULL",
            "UPDATE timeline SET scene_plan_id = 'p', piece_id = NULL",
            "UPDATE timeline_item SET scene = 1 WHERE piece = 1",
            "UPDATE timeline_item SET piece = 0",
            "UPDATE timeline_item SET piece = 1 WHERE track = 'music'",
        ] {
            assert!(conn.execute(broken, []).is_err(), "{broken}");
        }
    }

    #[test]
    fn saving_again_replaces_every_item() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        db.save_timeline(&cut(&project)).unwrap();
        let mut shorter = cut(&project);
        shorter.video.truncate(1);
        shorter.narration_items.clear();
        shorter.sfx_items.truncate(1);
        shorter.captions.as_mut().unwrap().lines.truncate(1);
        db.save_timeline(&shorter).unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(shorter));
    }

    #[test]
    fn a_timeline_needs_its_project() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut orphan = cut(&project);
        orphan.project = VideoProjectId::new();
        assert!(db.save_timeline(&orphan).is_err());
        assert_eq!(db.saved_timeline(orphan.project).unwrap(), None);
    }

    #[test]
    fn a_cut_saved_before_the_mix_existed_plays_the_default_mix() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut saved = cut(&project);
        saved.mix = Mix::default();
        db.save_timeline(&saved).unwrap();
        // As a cut saved by an older Bardo: no lane rows.
        db.conn().execute("DELETE FROM timeline_lane", []).unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn every_way_to_fill_a_frame_comes_back() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut cut = cut(&project);
        for framing in [Framing::Blur, Framing::Follow] {
            cut.video[1].framing = framing;
            db.save_timeline(&cut).unwrap();
            assert_eq!(db.saved_timeline(project.id).unwrap(), Some(cut.clone()));
        }
    }

    #[test]
    fn a_cut_saved_before_framing_existed_is_16_9_with_centered_crops() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let original = cut(&project);
        let mut saved = original.clone();
        saved.aspect = AspectRatio::Landscape;
        for item in &mut saved.video {
            item.framing = Framing::FILL;
        }
        db.save_timeline(&original).unwrap();
        // As a cut saved by an older Bardo: the columns' defaults.
        let conn = db.conn();
        conn.execute("UPDATE timeline SET aspect = '16:9'", [])
            .unwrap();
        conn.execute(
            "UPDATE timeline_item SET framing = 'crop', crop_x = 500, crop_y = 500",
            [],
        )
        .unwrap();
        drop(conn);
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn a_cut_saved_before_transitions_existed_has_cuts_only() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut saved = cut(&project);
        db.save_timeline(&saved).unwrap();
        // As a cut saved by an older Bardo: the new columns NULL.
        db.conn()
            .execute(
                "UPDATE timeline_item SET transition = NULL, transition_frames = NULL",
                [],
            )
            .unwrap();
        for item in &mut saved.video {
            item.transition = None;
        }
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn a_cut_saved_before_motions_existed_has_still_stills() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut saved = cut(&project);
        db.save_timeline(&saved).unwrap();
        // As a cut saved by an older Bardo: the new columns NULL.
        db.conn()
            .execute(
                "UPDATE timeline_item SET motion = NULL, motion_strength = NULL",
                [],
            )
            .unwrap();
        for item in &mut saved.video {
            item.motion = None;
        }
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn a_motion_needs_its_kind_and_strength() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        db.save_timeline(&cut(&project)).unwrap();
        db.conn()
            .execute(
                "UPDATE timeline_item SET motion = 'spin' WHERE motion IS NOT NULL",
                [],
            )
            .unwrap();
        assert!(db.saved_timeline(project.id).is_err());
        db.conn()
            .execute("UPDATE timeline_item SET motion = NULL", [])
            .unwrap();
        assert!(db.saved_timeline(project.id).is_err(), "a strength alone");
    }

    #[test]
    fn a_transition_needs_its_kind_and_length() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        db.save_timeline(&cut(&project)).unwrap();
        let conn = db.conn();
        assert!(
            conn.execute("UPDATE timeline_item SET transition_frames = 0", [])
                .is_err()
        );
        conn.execute(
            "UPDATE timeline_item SET transition = 'spin' WHERE transition IS NOT NULL",
            [],
        )
        .unwrap();
        drop(conn);
        assert!(db.saved_timeline(project.id).is_err());
        db.conn()
            .execute("UPDATE timeline_item SET transition = NULL", [])
            .unwrap();
        assert!(db.saved_timeline(project.id).is_err(), "a length alone");
    }

    #[test]
    fn crop_positions_out_of_range_are_refused() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        db.save_timeline(&cut(&project)).unwrap();
        let conn = db.conn();
        assert!(
            conn.execute("UPDATE timeline_item SET crop_x = 1001", [])
                .is_err()
        );
        assert!(
            conn.execute("UPDATE timeline SET aspect = '4:3'", [])
                .is_err()
        );
    }

    #[test]
    fn a_cut_saved_before_finishes_grades_nothing_and_keeps_no_clip_apart() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut saved = cut(&project);
        db.save_timeline(&saved).unwrap();
        // As a cut saved by an older Bardo: the migration's defaults.
        db.conn()
            .execute("UPDATE timeline SET finish = 'none'", [])
            .unwrap();
        db.conn()
            .execute("UPDATE timeline_item SET kept_as_is = 0", [])
            .unwrap();
        saved.finish = Finish::None;
        for item in &mut saved.video {
            item.kept_as_is = false;
        }
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved.clone()));
        // A finish of a newer Bardo reads as none.
        db.conn()
            .execute("UPDATE timeline SET finish = 'sepia'", [])
            .unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
        assert!(
            db.conn()
                .execute("UPDATE timeline_item SET kept_as_is = 2", [])
                .is_err()
        );
    }

    #[test]
    fn a_cut_saved_before_the_word_highlight_lights_none() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut saved = cut(&project);
        db.save_timeline(&saved).unwrap();
        // As a cut saved by an older Bardo: the migration's default.
        let default: String = db
            .conn()
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('timeline')
                 WHERE name = 'caption_highlight'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(default, "'off'");
        db.conn()
            .execute("UPDATE timeline SET caption_highlight = 'off'", [])
            .unwrap();
        saved.captions.as_mut().unwrap().highlight = CaptionHighlight::Off;
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn a_cut_saved_before_captions_existed_has_none() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut saved = cut(&project);
        db.save_timeline(&saved).unwrap();
        // As a cut saved by an older Bardo: the migration's defaults.
        db.conn()
            .execute(
                "UPDATE timeline SET has_captions = 0, captions_shown = 1,
                     caption_style = 'clean'",
                [],
            )
            .unwrap();
        db.conn()
            .execute("DELETE FROM timeline_caption", [])
            .unwrap();
        saved.captions = None;
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved.clone()));
        // Saving it so keeps it so.
        db.save_timeline(&saved).unwrap();
        assert_eq!(db.saved_timeline(project.id).unwrap(), Some(saved));
    }

    #[test]
    fn items_need_a_file_or_a_scene_but_not_both() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        db.save_timeline(&cut(&project)).unwrap();
        let conn = db.conn();
        assert!(
            conn.execute(
                "UPDATE timeline_item SET file = 'x.png' WHERE track = 'video' AND scene = 2",
                [],
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE timeline_item SET scene = 1 WHERE track = 'music'",
                [],
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE timeline_item SET file = NULL WHERE track = 'sfx'",
                [],
            )
            .is_err()
        );
    }
}
