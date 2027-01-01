use bardo_domain::{
    CaptionHighlight, CaptionStyle, GuideRendererId, MotionDefault, MotionPattern, OwnCut,
    OwnReviewSwitches, Transition, TransitionKind, VideoModels,
};
use bardo_domain::{
    ChannelId, Confidence, EvidenceScope, HookModel, JobId, Money, Niche, PerformanceEvidence,
    PerformanceReason, PersonaId, ProductId, ProductionMode, ProfileId, Reason, RepositoryError,
    Score, SpendCap, StyleChoice, Theme, ThemeId, ThemeIdea, ThemeRanking, ThemeRecord,
    ThemeRepository, VideoFormat, VideoLength, VideoProject, VideoProjectId, VideoSettings,
};
use rusqlite::{OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT_THEME: &str = "SELECT id, profile_id, channel_id, niche, title, angle, status,
        suggested_at, position, suggestion_job,
        fit_score, fit_confidence, trend_score, trend_confidence,
        competition_score, competition_confidence, ranked_by, ranked_at,
        performance_score, performance_confidence, performance_scope, performance_views,
        performance_videos, performance_projected, performance_basis, in_line_of,
        video_format, first_line, hook_score, hook_confidence
    FROM theme";

pub(crate) const SELECT_PROJECT: &str = "SELECT id, profile_id, channel_id, niche, theme_id, title, created_at, persona_id, \
     video_format, production_mode, spend_cap_micros, video_length, visual_style, \
     spend_cap_kind, product_id, \
     EXISTS (SELECT 1 FROM highlight_video h WHERE h.project_id = video_project.id), \
     hook_model, opening_text \
     FROM video_project";

#[derive(Debug, thiserror::Error)]
#[error("stored theme is invalid: {0}")]
struct InvalidRow(String);

fn invalid(detail: impl Into<String>) -> RepositoryError {
    boxed(InvalidRow(detail.into()))
}

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

fn niche(label: &str) -> Result<Niche, RepositoryError> {
    Niche::new(label).map_err(|error| invalid(format!("{error:?}")))
}

/// A theme row as stored, before domain validation.
struct ThemeRow {
    id: String,
    profile_id: String,
    channel_id: String,
    niche: String,
    title: String,
    angle: String,
    status: String,
    suggested_at: i64,
    position: i64,
    suggestion_job: Option<String>,
    fit: (Option<i64>, Option<f64>),
    trend: (Option<i64>, Option<f64>),
    competition: (Option<i64>, Option<f64>),
    ranked_by: Option<String>,
    ranked_at: Option<i64>,
    performance: PerformanceRow,
    in_line_of: Option<String>,
    format: Option<String>,
    first_line: String,
    hook: (Option<i64>, Option<f64>),
}

/// The past performance columns, all NULL or all set.
struct PerformanceRow {
    score: Option<i64>,
    confidence: Option<f64>,
    scope: Option<String>,
    views: Option<i64>,
    videos: Option<i64>,
    projected: Option<i64>,
    basis: Option<i64>,
}

impl PerformanceRow {
    fn into_reason(self) -> Result<Option<PerformanceReason>, RepositoryError> {
        let Some(score) = self.score else {
            return Ok(None);
        };
        let incomplete = || invalid("incomplete past performance");
        let count = |n: Option<i64>| -> Result<u32, RepositoryError> {
            u32::try_from(n.ok_or_else(incomplete)?).map_err(boxed)
        };
        let scope = self.scope.ok_or_else(incomplete)?;
        Ok(Some(PerformanceReason {
            reason: Reason {
                score: Score::new(u8::try_from(score).map_err(boxed)?),
                confidence: Confidence::new(self.confidence.ok_or_else(incomplete)?),
            },
            evidence: PerformanceEvidence {
                scope: EvidenceScope::from_code(&scope)
                    .ok_or_else(|| invalid(format!("unknown scope {scope}")))?,
                average_views: u64::try_from(self.views.ok_or_else(incomplete)?).map_err(boxed)?,
                videos: count(self.videos)?,
                projected: count(self.projected)?,
                basis: count(self.basis)?,
            },
        }))
    }
}

impl ThemeRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            profile_id: row.get(1)?,
            channel_id: row.get(2)?,
            niche: row.get(3)?,
            title: row.get(4)?,
            angle: row.get(5)?,
            status: row.get(6)?,
            suggested_at: row.get(7)?,
            position: row.get(8)?,
            suggestion_job: row.get(9)?,
            fit: (row.get(10)?, row.get(11)?),
            trend: (row.get(12)?, row.get(13)?),
            competition: (row.get(14)?, row.get(15)?),
            ranked_by: row.get(16)?,
            ranked_at: row.get(17)?,
            performance: PerformanceRow {
                score: row.get(18)?,
                confidence: row.get(19)?,
                scope: row.get(20)?,
                views: row.get(21)?,
                videos: row.get(22)?,
                projected: row.get(23)?,
                basis: row.get(24)?,
            },
            in_line_of: row.get(25)?,
            format: row.get(26)?,
            first_line: row.get(27)?,
            hook: (row.get(28)?, row.get(29)?),
        })
    }

    /// Rebuilds the theme through domain validation, so a row edited
    /// outside the app cannot load an invalid one.
    fn into_theme(self) -> Result<Theme, RepositoryError> {
        let reason = |(score, confidence): (Option<i64>, Option<f64>)| -> Option<Reason> {
            Some(Reason {
                score: Score::new(u8::try_from(score?).ok()?),
                confidence: Confidence::new(confidence?),
            })
        };
        let ranking = match (self.ranked_by, self.ranked_at) {
            (Some(model), Some(ranked_at)) => Some(ThemeRanking {
                hook: reason(self.hook),
                fit: reason(self.fit).ok_or_else(|| invalid("incomplete fit"))?,
                trend: reason(self.trend).ok_or_else(|| invalid("incomplete trend"))?,
                competition: reason(self.competition)
                    .ok_or_else(|| invalid("incomplete competition"))?,
                performance: self.performance.into_reason()?,
                model,
                ranked_at: from_unix_millis(ranked_at),
            }),
            _ => None,
        };
        let idea = ThemeIdea::opening_with(&self.title, &self.angle, &self.first_line)
            .map_err(|errors| invalid(format!("{errors:?}")))?;
        Ok(Theme::restore(ThemeRecord {
            id: ThemeId::from(uuid(&self.id)?),
            owner: ProfileId::from(uuid(&self.profile_id)?),
            channel: ChannelId::from(uuid(&self.channel_id)?),
            niche: niche(&self.niche)?,
            idea,
            status: self.status.parse().map_err(boxed)?,
            ranking,
            suggested_at: from_unix_millis(self.suggested_at),
            position: u32::try_from(self.position).map_err(boxed)?,
            suggestion_job: self
                .suggestion_job
                .as_deref()
                .map(uuid)
                .transpose()?
                .map(JobId::from),
            in_line_of: self.in_line_of,
            format: self
                .format
                .map(|code| code.parse::<VideoFormat>().map_err(boxed))
                .transpose()?,
        }))
    }
}

pub(crate) fn upsert_theme(tx: &Transaction<'_>, theme: &Theme) -> Result<(), RepositoryError> {
    let ranking = theme.ranking();
    let reason = |pick: fn(&ThemeRanking) -> Reason| {
        ranking.map(|ranking| {
            let reason = pick(ranking);
            (i64::from(reason.score.value()), reason.confidence.value())
        })
    };
    let fit = reason(|r| r.fit);
    let trend = reason(|r| r.trend);
    let competition = reason(|r| r.competition);
    let performance = ranking.and_then(|ranking| ranking.performance);
    let evidence = performance.map(|performance| performance.evidence);
    let hook = ranking.and_then(|ranking| ranking.hook);
    tx.execute(
        "INSERT INTO theme (id, profile_id, channel_id, niche, title, angle, status,
             suggested_at, position, suggestion_job,
             fit_score, fit_confidence, trend_score, trend_confidence,
             competition_score, competition_confidence, ranked_by, ranked_at,
             performance_score, performance_confidence, performance_scope, performance_views,
             performance_videos, performance_projected, performance_basis, in_line_of,
             video_format, first_line, hook_score, hook_confidence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
             ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28,
             ?29, ?30)
         ON CONFLICT (id) DO UPDATE SET
             niche = excluded.niche,
             title = excluded.title,
             angle = excluded.angle,
             status = excluded.status,
             fit_score = excluded.fit_score,
             fit_confidence = excluded.fit_confidence,
             trend_score = excluded.trend_score,
             trend_confidence = excluded.trend_confidence,
             competition_score = excluded.competition_score,
             competition_confidence = excluded.competition_confidence,
             ranked_by = excluded.ranked_by,
             ranked_at = excluded.ranked_at,
             performance_score = excluded.performance_score,
             performance_confidence = excluded.performance_confidence,
             performance_scope = excluded.performance_scope,
             performance_views = excluded.performance_views,
             performance_videos = excluded.performance_videos,
             performance_projected = excluded.performance_projected,
             performance_basis = excluded.performance_basis,
             first_line = excluded.first_line,
             hook_score = excluded.hook_score,
             hook_confidence = excluded.hook_confidence",
        params![
            theme.id.to_string(),
            theme.owner.to_string(),
            theme.channel.to_string(),
            theme.niche.label(),
            theme.idea().title(),
            theme.idea().angle(),
            theme.status().code(),
            to_unix_millis(theme.suggested_at),
            i64::from(theme.position),
            theme.suggestion_job.map(|job| job.to_string()),
            fit.map(|(score, _)| score),
            fit.map(|(_, confidence)| confidence),
            trend.map(|(score, _)| score),
            trend.map(|(_, confidence)| confidence),
            competition.map(|(score, _)| score),
            competition.map(|(_, confidence)| confidence),
            ranking.map(|ranking| ranking.model.as_str()),
            ranking.map(|ranking| to_unix_millis(ranking.ranked_at)),
            performance.map(|p| i64::from(p.reason.score.value())),
            performance.map(|p| p.reason.confidence.value()),
            evidence.map(|e| e.scope.code()),
            evidence.map(|e| i64::try_from(e.average_views).unwrap_or(i64::MAX)),
            evidence.map(|e| i64::from(e.videos)),
            evidence.map(|e| i64::from(e.projected)),
            evidence.map(|e| i64::from(e.basis)),
            theme.in_line_of.as_deref(),
            theme.format.map(VideoFormat::code),
            theme.idea().first_line().unwrap_or_default(),
            hook.map(|reason| i64::from(reason.score.value())),
            hook.map(|reason| reason.confidence.value()),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

/// A video project row as stored.
pub(crate) struct ProjectRow {
    id: String,
    owner: String,
    channel: Option<String>,
    niche: String,
    theme: Option<String>,
    title: String,
    created_at: i64,
    persona: Option<String>,
    format: Option<String>,
    production: Option<String>,
    spend_cap: Option<i64>,
    length: Option<String>,
    style: Option<String>,
    spend_cap_kind: String,
    product: Option<String>,
    highlight: bool,
    hook_model: String,
    opening_text: bool,
}

impl ProjectRow {
    pub(crate) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            owner: row.get(1)?,
            channel: row.get(2)?,
            niche: row.get(3)?,
            theme: row.get(4)?,
            title: row.get(5)?,
            created_at: row.get(6)?,
            persona: row.get(7)?,
            format: row.get(8)?,
            production: row.get(9)?,
            spend_cap: row.get(10)?,
            length: row.get(11)?,
            style: row.get(12)?,
            spend_cap_kind: row.get(13)?,
            product: row.get(14)?,
            highlight: row.get(15)?,
            hook_model: row.get(16)?,
            opening_text: row.get(17)?,
        })
    }

    pub(crate) fn into_project(self) -> Result<VideoProject, RepositoryError> {
        Ok(VideoProject {
            id: VideoProjectId::from(uuid(&self.id)?),
            owner: ProfileId::from(uuid(&self.owner)?),
            channel: self
                .channel
                .map(|id| uuid(&id).map(ChannelId::from))
                .transpose()?,
            niche: niche(&self.niche)?,
            theme: self
                .theme
                .map(|id| uuid(&id).map(ThemeId::from))
                .transpose()?,
            title: self.title,
            created_at: from_unix_millis(self.created_at),
            persona: self
                .persona
                .map(|id| uuid(&id).map(PersonaId::from))
                .transpose()?,
            format: self
                .format
                .map(|code| code.parse::<VideoFormat>().map_err(boxed))
                .transpose()?,
            production: self
                .production
                .map(|code| code.parse::<ProductionMode>().map_err(boxed))
                .transpose()?,
            hook_model: self.hook_model.parse().map_err(boxed)?,
            opening_text: self.opening_text,
            spend_cap: SpendCap::restore(
                &self.spend_cap_kind,
                self.spend_cap
                    .map(|micros| u64::try_from(micros).map(Money::from_micros).map_err(boxed))
                    .transpose()?,
            )
            .map_err(boxed)?,
            length: self
                .length
                .map(|code| code.parse::<VideoLength>().map_err(boxed))
                .transpose()?,
            // A style of a newer Bardo reads as the notes.
            style: self.style.as_deref().map(StyleChoice::from_code),
            product: self
                .product
                .map(|id| uuid(&id).map(ProductId::from))
                .transpose()?,
            highlight: self.highlight,
        })
    }
}

/// Saves the approved theme and the project it starts, inside `tx`.
pub(crate) fn insert_project(
    tx: &Transaction<'_>,
    theme: &Theme,
    project: &VideoProject,
) -> Result<(), RepositoryError> {
    upsert_theme(tx, theme)?;
    insert_project_row(tx, project)
}

/// Saves a channel's video inside `tx`, its theme already there if it has
/// one.
pub(crate) fn insert_project_row(
    tx: &Transaction<'_>,
    project: &VideoProject,
) -> Result<(), RepositoryError> {
    tx.execute(
        "INSERT INTO video_project (id, profile_id, channel_id, niche, theme_id, title,
                                    created_at, persona_id, video_format, production_mode,
                                    spend_cap_micros, video_length, visual_style,
                                    spend_cap_kind, product_id, hook_model,
                                    opening_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                 ?17)",
        params![
            project.id.to_string(),
            project.owner.to_string(),
            project.channel.map(|id| id.to_string()),
            project.niche.label(),
            project.theme.map(|id| id.to_string()),
            project.title,
            to_unix_millis(project.created_at),
            project.persona.map(|id| id.to_string()),
            project.format.map(VideoFormat::code),
            project.production.map(ProductionMode::code),
            project.spend_cap.own().map(micros).transpose()?,
            project.length.map(VideoLength::code),
            project.style.map(StyleChoice::code),
            project.spend_cap.code(),
            project.product.map(|id| id.to_string()),
            project.hook_model.code(),
            project.opening_text,
        ],
    )
    .map_err(boxed)?;
    // A video of a project that has its folder keeps its media there from
    // the start, in a folder named from its title now (ADR-0047).
    tx.execute(
        "UPDATE video_project SET folder_name = ?2, folder_project_id = (
             SELECT c.owner_project_id FROM channel c
             JOIN project p ON p.id = c.owner_project_id
             WHERE c.id = video_project.channel_id AND p.folder IS NOT NULL)
         WHERE id = ?1 AND EXISTS (
             SELECT 1 FROM channel c JOIN project p ON p.id = c.owner_project_id
             WHERE c.id = video_project.channel_id AND p.folder IS NOT NULL)",
        params![
            project.id.to_string(),
            bardo_domain::video_folder_name(&project.title, project.id),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

/// Saves a loose video and its settings inside `tx`, its folder under
/// `folder`. A loose ad keeps its product (#692).
pub(crate) fn insert_loose(
    tx: &Transaction<'_>,
    project: &VideoProject,
    settings: &VideoSettings,
    folder: &std::path::Path,
) -> Result<(), RepositoryError> {
    tx.execute(
        "INSERT INTO video_project (id, profile_id, channel_id, niche, theme_id, title,
                                    created_at, persona_id, video_format, production_mode,
                                    spend_cap_micros, video_length, visual_style,
                                    spend_cap_kind, product_id, folder_name, loose_folder,
                                    hook_model, opening_text)
         VALUES (?1, ?2, NULL, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                 ?15, ?16, ?17)",
        params![
            project.id.to_string(),
            project.owner.to_string(),
            project.niche.label(),
            project.title,
            to_unix_millis(project.created_at),
            project.persona.map(|id| id.to_string()),
            project.format.map(VideoFormat::code),
            project.production.map(ProductionMode::code),
            project.spend_cap.own().map(micros).transpose()?,
            project.length.map(VideoLength::code),
            project.style.map(StyleChoice::code),
            project.spend_cap.code(),
            project.product.map(|id| id.to_string()),
            bardo_domain::video_folder_name(&project.title, project.id),
            crate::folders::path_text(folder),
            project.hook_model.code(),
            project.opening_text,
        ],
    )
    .map_err(boxed)?;
    crate::channel::save_video_settings(tx, &project.id.to_string(), settings)
}

/// The theme an approved ad angle became holds an ad project's title and
/// angle; it is no idea of the channel's own.
const NOT_AN_AD: &str = "NOT EXISTS (SELECT 1 FROM ad_angle WHERE ad_angle.theme_id = theme.id)";

impl ThemeRepository for Database {
    fn themes(&self, channel: ChannelId) -> Result<Vec<Theme>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(&format!(
                "{SELECT_THEME} WHERE channel_id = ?1 AND {NOT_AN_AD}
                 ORDER BY suggested_at, position"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([channel.to_string()], ThemeRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(ThemeRow::into_theme).collect()
    }

    fn theme(&self, id: ThemeId) -> Result<Option<Theme>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                &format!("{SELECT_THEME} WHERE id = ?1"),
                [id.to_string()],
                ThemeRow::read,
            )
            .optional()
            .map_err(boxed)?;
        row.map(ThemeRow::into_theme).transpose()
    }

    fn save_themes(&self, themes: &[Theme]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for theme in themes {
            upsert_theme(&tx, theme)?;
        }
        tx.commit().map_err(boxed)
    }

    fn start_project(&self, theme: &Theme, project: &VideoProject) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        insert_project(&tx, theme, project)?;
        tx.commit().map_err(boxed)
    }

    fn start_loose(
        &self,
        project: &VideoProject,
        settings: &VideoSettings,
        folder: &std::path::Path,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        insert_loose(&tx, project, settings, folder)?;
        tx.commit().map_err(boxed)
    }

    fn loose_projects(&self, owner: ProfileId) -> Result<Vec<VideoProject>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(&format!(
                "{SELECT_PROJECT} WHERE profile_id = ?1 AND channel_id IS NULL
                 ORDER BY created_at DESC"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], ProjectRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(ProjectRow::into_project).collect()
    }

    fn video_settings(&self, id: VideoProjectId) -> Result<Option<VideoSettings>, RepositoryError> {
        crate::channel::video_settings(&self.conn(), &id.to_string())
    }

    fn save_video_settings(
        &self,
        id: VideoProjectId,
        settings: &VideoSettings,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let video = id.to_string();
        if crate::channel::video_settings(&tx, &video)?.is_none() {
            return Err(invalid(
                "a video that follows its channel holds no settings",
            ));
        }
        crate::channel::save_video_settings(&tx, &video, settings)?;
        tx.commit().map_err(boxed)
    }

    fn move_loose(&self, id: VideoProjectId, channel: ChannelId) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let changed = tx
            .execute(
                "UPDATE video_project SET channel_id = ?2
                 WHERE id = ?1 AND channel_id IS NULL
                   AND EXISTS (SELECT 1 FROM channel c WHERE c.id = ?2
                               AND c.profile_id = video_project.profile_id)",
                params![id.to_string(), channel.to_string()],
            )
            .map_err(boxed)?;
        if changed != 1 {
            return Err(invalid(
                "only a loose video moves to a channel of its profile",
            ));
        }
        // Its renders were for file targets the channel's accounts replace.
        tx.execute("DELETE FROM render WHERE project_id = ?1", [id.to_string()])
            .map_err(boxed)?;
        tx.commit().map_err(boxed)
    }

    fn projects(&self, channel: ChannelId) -> Result<Vec<VideoProject>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(&format!(
                "{SELECT_PROJECT} WHERE channel_id = ?1 ORDER BY created_at DESC"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([channel.to_string()], ProjectRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(ProjectRow::into_project).collect()
    }

    fn project(&self, id: VideoProjectId) -> Result<Option<VideoProject>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                &format!("{SELECT_PROJECT} WHERE id = ?1"),
                [id.to_string()],
                ProjectRow::read,
            )
            .optional()
            .map_err(boxed)?;
        row.map(ProjectRow::into_project).transpose()
    }

    fn set_project_persona(
        &self,
        id: VideoProjectId,
        persona: Option<PersonaId>,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET persona_id = ?2 WHERE id = ?1",
                params![id.to_string(), persona.map(|id| id.to_string())],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn set_project_format(
        &self,
        id: VideoProjectId,
        format: Option<VideoFormat>,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET video_format = ?2 WHERE id = ?1",
                params![id.to_string(), format.map(VideoFormat::code)],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn set_project_production(
        &self,
        id: VideoProjectId,
        mode: Option<ProductionMode>,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET production_mode = ?2 WHERE id = ?1",
                params![id.to_string(), mode.map(ProductionMode::code)],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn set_project_hook_model(
        &self,
        id: VideoProjectId,
        model: HookModel,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET hook_model = ?2 WHERE id = ?1",
                params![id.to_string(), model.code()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn set_project_spend_cap(
        &self,
        id: VideoProjectId,
        cap: SpendCap,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET spend_cap_micros = ?2, spend_cap_kind = ?3
                 WHERE id = ?1",
                params![
                    id.to_string(),
                    cap.own().map(micros).transpose()?,
                    cap.code()
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn set_project_length(
        &self,
        id: VideoProjectId,
        length: Option<VideoLength>,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET video_length = ?2 WHERE id = ?1",
                params![id.to_string(), length.map(VideoLength::code)],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn set_project_style(
        &self,
        id: VideoProjectId,
        style: Option<StyleChoice>,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET visual_style = ?2 WHERE id = ?1",
                params![id.to_string(), style.map(StyleChoice::code)],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn own_cut(&self, id: VideoProjectId) -> Result<OwnCut, RepositoryError> {
        type Row = (
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
            Option<String>,
            Option<String>,
            bool,
        );
        let row: Option<Row> = self
            .conn()
            .query_row(
                "SELECT own_caption_style, own_caption_highlight, own_transition,
                        own_transition_frames, own_motion, own_motion_strength,
                        own_motion_depth
                 FROM video_project WHERE id = ?1",
                [id.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((style, highlight, transition, frames, motion, strength, depth)) = row else {
            return Ok(OwnCut::default());
        };
        // A code of a newer Bardo follows the channel: the video still
        // opens.
        fn parsed<T: std::str::FromStr>(code: Option<String>) -> Option<T> {
            code.and_then(|code| code.parse().ok())
        }
        Ok(OwnCut {
            caption_style: parsed(style),
            caption_highlight: parsed(highlight),
            transition: match (parsed::<TransitionKind>(transition), frames) {
                (Some(kind), Some(frames)) => Some(Transition::new(
                    kind,
                    u32::try_from(frames).unwrap_or(Transition::DEFAULT_FRAMES),
                )),
                _ => None,
            },
            motion: match (parsed::<MotionPattern>(motion), parsed(strength)) {
                (Some(pattern), Some(strength)) => {
                    Some(MotionDefault::new(pattern, strength).with_depth(depth))
                }
                _ => None,
            },
        })
    }

    fn set_own_cut(&self, id: VideoProjectId, own: &OwnCut) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET own_caption_style = ?2, own_caption_highlight = ?3,
                     own_transition = ?4, own_transition_frames = ?5, own_motion = ?6,
                     own_motion_strength = ?7, own_motion_depth = ?8
                 WHERE id = ?1",
                params![
                    id.to_string(),
                    own.caption_style.map(CaptionStyle::code),
                    own.caption_highlight.map(CaptionHighlight::code),
                    own.transition.map(|transition| transition.kind.code()),
                    own.transition.map(|transition| transition.frames()),
                    own.motion.map(|motion| motion.pattern.code()),
                    own.motion.map(|motion| motion.strength.code()),
                    own.motion.is_some_and(|motion| motion.depth),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn own_models(&self, id: VideoProjectId) -> Result<VideoModels, RepositoryError> {
        type Pair = (Option<String>, Option<String>);
        let row: Option<(Pair, Pair, Pair, Pair)> = self
            .conn()
            .query_row(
                "SELECT own_text_provider, own_text_model, own_picture_provider,
                        own_picture_model, own_clip_provider, own_clip_model,
                        own_guide_renderer, own_checker
                 FROM video_project WHERE id = ?1",
                [id.to_string()],
                |row| {
                    Ok((
                        (row.get(0)?, row.get(1)?),
                        (row.get(2)?, row.get(3)?),
                        (row.get(4)?, row.get(5)?),
                        (row.get(6)?, row.get(7)?),
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((text, picture, clip, (guide, checker))) = row else {
            return Ok(VideoModels::default());
        };
        Ok(VideoModels {
            text: crate::channel::text_model(text)?,
            picture: crate::channel::picture_model(picture)?,
            clip: crate::channel::clip_model(clip)?,
            // A renderer of a newer Bardo follows Settings: both draw the
            // same guide, and neither is paid.
            guide: guide.as_deref().and_then(GuideRendererId::from_code),
            checker: crate::channel::checker(checker)?,
        })
    }

    fn set_own_models(&self, id: VideoProjectId, own: &VideoModels) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET own_text_provider = ?2, own_text_model = ?3,
                     own_picture_provider = ?4, own_picture_model = ?5, own_clip_provider = ?6,
                     own_clip_model = ?7, own_guide_renderer = ?8,
                     own_checker = ?9
                 WHERE id = ?1",
                params![
                    id.to_string(),
                    own.text.as_ref().map(|model| model.provider().code()),
                    own.text.as_ref().map(|model| model.model()),
                    own.picture.as_ref().map(|model| model.provider().code()),
                    own.picture.as_ref().map(|model| model.model()),
                    own.clip.as_ref().map(|model| model.provider().code()),
                    own.clip.as_ref().map(|model| model.model()),
                    own.guide.map(GuideRendererId::code),
                    own.checker.as_ref().map(ToString::to_string),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn own_reviews(&self, id: VideoProjectId) -> Result<OwnReviewSwitches, RepositoryError> {
        let codes: Option<String> = self
            .conn()
            .query_row(
                "SELECT own_reviews FROM video_project WHERE id = ?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)?;
        Ok(codes
            .map(|codes| OwnReviewSwitches::from_codes(&codes))
            .unwrap_or_default())
    }

    fn set_own_reviews(
        &self,
        id: VideoProjectId,
        own: OwnReviewSwitches,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET own_reviews = ?2 WHERE id = ?1",
                params![id.to_string(), own.codes()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn project_opened(
        &self,
        id: VideoProjectId,
        at: std::time::SystemTime,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET opened_at = ?2 WHERE id = ?1",
                params![id.to_string(), to_unix_millis(at)],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn opened_projects(
        &self,
        owner: ProfileId,
    ) -> Result<Vec<(VideoProjectId, std::time::SystemTime)>, RepositoryError> {
        let rows: Vec<(String, i64)> = self
            .conn()
            .prepare_cached(
                "SELECT id, opened_at FROM video_project
                 WHERE profile_id = ?1 AND opened_at IS NOT NULL",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(id, at)| Ok((VideoProjectId::from(uuid(&id)?), from_unix_millis(at))))
            .collect()
    }

    fn cut_opened(
        &self,
        id: VideoProjectId,
        at: std::time::SystemTime,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE video_project SET cut_opened_at = ?2 WHERE id = ?1",
                params![id.to_string(), to_unix_millis(at)],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn was_cut_opened(&self, id: VideoProjectId) -> Result<bool, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM video_project
                                WHERE id = ?1 AND cut_opened_at IS NOT NULL)",
                [id.to_string()],
                |row| row.get(0),
            )
            .map_err(boxed)
    }
}

/// A cap as stored.
fn micros(cap: Money) -> Result<i64, RepositoryError> {
    i64::try_from(cap.micros()).map_err(boxed)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        Channel, ChannelDetails, ChannelDraft, ChannelRepository, ProfileRepository, ThemeStatus,
        UiLanguage, UserProfile,
    };

    use super::*;

    fn time(secs: u64) -> SystemTime {
        // Whole milliseconds, as stored.
        SystemTime::UNIX_EPOCH + Duration::from_millis(secs * 1000 + 250)
    }

    fn setup() -> (Database, Channel) {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        let details = ChannelDetails::validate(ChannelDraft {
            name: "Space Archives".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
        let channel = Channel::new(
            profile.id,
            crate::project::test_project(&db, profile.id),
            details,
        );
        ChannelRepository::save(&db, &channel).unwrap();
        (db, channel)
    }

    fn theme(channel: &Channel, title: &str, position: u32) -> Theme {
        Theme::suggested(
            channel.owner,
            channel.id,
            Niche::new("Space History").unwrap(),
            ThemeIdea::new(title, "An angle with açaí and 🚀.").unwrap(),
            time(1_800_000_000),
            position,
            Some(JobId::new()),
        )
    }

    fn loose_settings(title: &str) -> (ThemeIdea, VideoSettings) {
        let idea = ThemeIdea::new(title, "Told with a coin").unwrap();
        let source = ChannelDetails::validate(ChannelDraft {
            name: "Céu Profundo".into(),
            niche: "space history".into(),
            aesthetic_notes: "Ink on paper".into(),
            language: bardo_domain::ContentLanguage::Portuguese,
            country: bardo_domain::Country::Brazil,
            format: VideoFormat::Long,
            ..ChannelDraft::default()
        })
        .unwrap();
        let settings = VideoSettings::starting(&idea, Some(&source), |_| true);
        (idea, settings)
    }

    #[test]
    fn a_loose_video_keeps_its_settings_and_lists_apart_from_channels() {
        let (db, channel) = setup();
        let (idea, settings) = loose_settings("Why the Moon drifts away");
        let video = bardo_domain::loose_video(channel.owner, &idea, &settings, time(1_800_000_100));
        let folder = std::path::Path::new("/docs/Bardo/Global/Loose videos");
        db.start_loose(&video, &settings, folder).unwrap();

        assert_eq!(db.project(video.id).unwrap(), Some(video.clone()));
        assert_eq!(
            db.loose_projects(channel.owner).unwrap(),
            std::slice::from_ref(&video)
        );
        assert!(db.projects(channel.id).unwrap().is_empty());
        assert_eq!(db.video_settings(video.id).unwrap(), Some(settings.clone()));
        // Its settings can be saved again (#504).
        let settings = VideoSettings {
            details: ChannelDetails::validate(ChannelDraft {
                graphics: Some(bardo_domain::STARTING_GRAPHICS[3].graphics),
                propose_composed: Some(false),
                propose_custom: Some(true),
                propose_maps: Some(true),
                ..ChannelDraft::from(&settings.details)
            })
            .unwrap(),
            ..settings
        };
        db.save_video_settings(video.id, &settings).unwrap();
        assert_eq!(db.video_settings(video.id).unwrap(), Some(settings.clone()));
        assert_eq!(
            bardo_domain::VideoFolders::video_folder_path(&db, video.id),
            Some(folder.join(bardo_domain::video_folder_name(&video.title, video.id)))
        );

        // Moved into a project: it has the channel and keeps its settings.
        db.move_loose(video.id, channel.id).unwrap();
        let moved = db.project(video.id).unwrap().unwrap();
        assert_eq!(moved.channel, Some(channel.id));
        assert_eq!(moved.theme, None);
        assert!(db.loose_projects(channel.owner).unwrap().is_empty());
        assert_eq!(db.projects(channel.id).unwrap(), [moved]);
        assert_eq!(db.video_settings(video.id).unwrap(), Some(settings));
        // Its media waits for the move, from the loose videos' folder.
        let to_move = bardo_domain::FolderRepository::videos_to_move(&db, channel.owner).unwrap();
        let waiting = to_move.iter().find(|v| v.video == video.id).unwrap();
        assert_eq!(waiting.to, channel.project);
        assert_eq!(
            waiting.from_loose.as_deref(),
            Some(folder.join(waiting.folder_name()).as_path())
        );
        bardo_domain::FolderRepository::set_video_folder(
            &db,
            video.id,
            channel.project,
            &waiting.folder_name(),
        )
        .unwrap();
        assert_eq!(
            bardo_domain::FolderRepository::loose_folder(&db, video.id).unwrap(),
            None
        );
        // A video moves to a channel once.
        assert!(db.move_loose(video.id, channel.id).is_err());
    }

    #[test]
    fn a_channel_s_video_has_no_settings_of_its_own() {
        let (db, channel) = setup();
        let mut t = theme(&channel, "Apollo 11", 0);
        let project = t.approve(time(1_800_000_050)).unwrap();
        db.start_project(&t, &project).unwrap();
        assert_eq!(db.video_settings(project.id).unwrap(), None);
        let (_, settings) = loose_settings("Another");
        assert!(db.save_video_settings(project.id, &settings).is_err());
        assert_eq!(db.video_settings(project.id).unwrap(), None);
        assert!(db.loose_projects(channel.owner).unwrap().is_empty());
    }

    fn ranking() -> ThemeRanking {
        let reason = |score, confidence| Reason {
            score: Score::new(score),
            confidence: Confidence::new(confidence),
        };
        ThemeRanking {
            hook: None,
            fit: reason(80, 0.81),
            trend: reason(55, 0.6),
            competition: reason(30, 0.725),
            performance: None,
            model: "jev-1.13.0".into(),
            ranked_at: time(1_800_000_100),
        }
    }

    #[test]
    fn a_theme_keeps_the_style_it_was_suggested_in_the_line_of() {
        let (db, channel) = setup();
        let plain = theme(&channel, "Apollo 11", 0);
        let mut lined = theme(&channel, "Gemini 8", 1).in_line_of("Quiet explainer");
        db.save_themes(&[plain.clone(), lined.clone()]).unwrap();
        assert_eq!(db.theme(plain.id).unwrap().unwrap().in_line_of, None);
        assert_eq!(db.theme(lined.id).unwrap(), Some(lined.clone()));

        // Set once: a later save, ranked or edited, never changes it.
        lined.rank(ranking()).unwrap();
        lined.in_line_of = None;
        db.save_themes(std::slice::from_ref(&lined)).unwrap();
        let read = db.theme(lined.id).unwrap().unwrap();
        assert!(read.ranking().is_some());
        assert_eq!(read.in_line_of.as_deref(), Some("Quiet explainer"));
    }

    #[test]
    fn themes_round_trip_with_and_without_a_ranking() {
        let (db, channel) = setup();
        let mut ranked = theme(&channel, "Ranked", 0);
        ranked.rank(ranking()).unwrap();
        let unranked = theme(&channel, "Unranked", 1);

        db.save_themes(&[ranked.clone(), unranked.clone()]).unwrap();

        assert_eq!(db.themes(channel.id).unwrap(), [ranked.clone(), unranked]);
        assert_eq!(db.theme(ranked.id).unwrap(), Some(ranked));
        assert_eq!(db.theme(ThemeId::new()).unwrap(), None);
    }

    #[test]
    fn a_ranking_keeps_its_past_performance() {
        let (db, channel) = setup();
        let mut ranked = theme(&channel, "With history", 0);
        let mut with_history = ranking();
        with_history.performance = Some(PerformanceReason {
            reason: Reason {
                score: Score::new(72),
                confidence: Confidence::new(0.64),
            },
            evidence: PerformanceEvidence {
                scope: EvidenceScope::Channel,
                average_views: 12_345,
                videos: 3,
                projected: 1,
                basis: 3,
            },
        });
        ranked.rank(with_history).unwrap();
        db.save_themes(std::slice::from_ref(&ranked)).unwrap();
        assert_eq!(db.theme(ranked.id).unwrap(), Some(ranked.clone()));

        // A ranking without history clears every column.
        ranked.edit(ThemeIdea::new("Edited", "").unwrap()).unwrap();
        ranked.rank(ranking()).unwrap();
        db.save_themes(std::slice::from_ref(&ranked)).unwrap();
        assert_eq!(db.theme(ranked.id).unwrap(), Some(ranked));
    }

    #[test]
    fn a_theme_keeps_its_format_its_first_line_and_whether_it_holds() {
        let (db, channel) = setup();
        let mut long = theme(&channel, "Long", 0).for_format(VideoFormat::Long);
        let line = "O rádio ficou mudo às 3h12.";
        long.edit(ThemeIdea::opening_with("Long", "", line).unwrap())
            .unwrap();
        let mut held = ranking();
        held.hook = Some(Reason {
            score: Score::new(91),
            confidence: Confidence::new(0.55),
        });
        long.rank(held).unwrap();
        db.save_themes(std::slice::from_ref(&long)).unwrap();
        assert_eq!(db.theme(long.id).unwrap(), Some(long.clone()));

        // The format is set once; the rest follows the idea.
        long.edit(ThemeIdea::new("Long", "").unwrap()).unwrap();
        long.format = None;
        db.save_themes(std::slice::from_ref(&long)).unwrap();
        let read = db.theme(long.id).unwrap().unwrap();
        assert_eq!(read.format, Some(VideoFormat::Long));
        assert_eq!(read.idea().first_line(), None);
        assert_eq!(read.ranking(), None);

        // The video starts in it.
        let mut read = read;
        let video = read.approve(time(1_800_000_200)).unwrap();
        db.start_project(&read, &video).unwrap();
        let video = db.project(video.id).unwrap().unwrap();
        assert_eq!(video.format, Some(VideoFormat::Long));
    }

    #[test]
    fn a_score_without_its_confidence_or_ranking_is_refused() {
        let (db, channel) = setup();
        let mut ranked = theme(&channel, "Ranked", 0);
        ranked.rank(ranking()).unwrap();
        let unranked = theme(&channel, "Unranked", 1);
        db.save_themes(&[ranked.clone(), unranked.clone()]).unwrap();
        let conn = db.conn.lock().unwrap();
        for (id, set) in [
            (ranked.id, "hook_score = 50"),
            (ranked.id, "hook_confidence = 0.5"),
            (unranked.id, "hook_score = 50, hook_confidence = 0.5"),
        ] {
            let refused = conn.execute(
                &format!("UPDATE theme SET {set} WHERE id = ?1"),
                [id.to_string()],
            );
            assert!(refused.is_err(), "{set}");
        }
    }

    #[test]
    fn half_a_past_performance_is_refused() {
        let (db, channel) = setup();
        let mut ranked = theme(&channel, "Ranked", 0);
        ranked.rank(ranking()).unwrap();
        db.save_themes(std::slice::from_ref(&ranked)).unwrap();
        let conn = db.conn.lock().unwrap();
        let partial = conn.execute(
            "UPDATE theme SET performance_score = 50 WHERE id = ?1",
            [ranked.id.to_string()],
        );
        assert!(partial.is_err(), "a score needs its evidence");
        let orphan = conn.execute(
            "UPDATE theme SET performance_views = 50 WHERE id = ?1",
            [ranked.id.to_string()],
        );
        assert!(orphan.is_err(), "evidence needs its score");
    }

    #[test]
    fn saving_again_updates_the_theme() {
        let (db, channel) = setup();
        let mut saved = theme(&channel, "Old", 0);
        saved.rank(ranking()).unwrap();
        db.save_themes(std::slice::from_ref(&saved)).unwrap();

        saved.edit(ThemeIdea::new("New", "").unwrap()).unwrap();
        saved.discard().unwrap();
        db.save_themes(std::slice::from_ref(&saved)).unwrap();

        let stored = db.theme(saved.id).unwrap().unwrap();
        assert_eq!(stored.idea().title(), "New");
        assert_eq!(stored.status(), ThemeStatus::Discarded);
        assert_eq!(stored.ranking(), None);
        assert_eq!(db.themes(channel.id).unwrap().len(), 1);
    }

    #[test]
    fn starting_a_project_saves_the_approved_theme_and_the_project() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();

        db.start_project(&approved, &project).unwrap();

        assert_eq!(
            db.theme(approved.id).unwrap().unwrap().status(),
            ThemeStatus::Approved
        );
        assert_eq!(
            db.projects(channel.id).unwrap(),
            std::slice::from_ref(&project)
        );
        assert_eq!(db.project(project.id).unwrap().as_ref(), Some(&project));
        assert_eq!(db.project(VideoProjectId::new()).unwrap(), None);

        // One project per theme: a second one fails and changes nothing.
        let mut again = project.clone();
        again.id = VideoProjectId::new();
        assert!(db.start_project(&approved, &again).is_err());
        assert_eq!(db.projects(channel.id).unwrap(), [project]);
    }

    #[test]
    fn a_video_keeps_when_it_was_opened_last() {
        let (db, channel) = setup();
        let mut first = theme(&channel, "First", 0);
        let mut second = theme(&channel, "Second", 1);
        db.save_themes(&[first.clone(), second.clone()]).unwrap();
        let opened = first.approve(time(1_800_000_000)).unwrap();
        let never = second.approve(time(1_800_000_500)).unwrap();
        db.start_project(&first, &opened).unwrap();
        db.start_project(&second, &never).unwrap();
        assert_eq!(db.opened_projects(opened.owner).unwrap(), vec![]);

        db.project_opened(opened.id, time(1_800_001_000)).unwrap();
        db.project_opened(opened.id, time(1_800_002_000)).unwrap();

        assert_eq!(
            db.opened_projects(opened.owner).unwrap(),
            vec![(opened.id, time(1_800_002_000))]
        );

        // Its cut is another thing to open.
        assert!(!db.was_cut_opened(opened.id).unwrap());
        db.cut_opened(opened.id, time(1_800_003_000)).unwrap();
        assert!(db.was_cut_opened(opened.id).unwrap());
        assert!(!db.was_cut_opened(never.id).unwrap());
    }

    #[test]
    fn projects_list_newest_first() {
        let (db, channel) = setup();
        let mut first = theme(&channel, "First", 0);
        let mut second = theme(&channel, "Second", 1);
        db.save_themes(&[first.clone(), second.clone()]).unwrap();
        let older = first.approve(time(1_800_000_000)).unwrap();
        let newer = second.approve(time(1_800_000_500)).unwrap();
        db.start_project(&first, &older).unwrap();
        db.start_project(&second, &newer).unwrap();

        let titles: Vec<_> = db
            .projects(channel.id)
            .unwrap()
            .into_iter()
            .map(|project| project.title)
            .collect();
        assert_eq!(titles, ["Second", "First"]);
    }

    #[test]
    fn a_project_keeps_its_own_format_or_follows_its_channel() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();
        assert_eq!(db.project(project.id).unwrap().unwrap().format, None);

        db.set_project_format(project.id, Some(VideoFormat::Long))
            .unwrap();
        assert_eq!(
            db.project(project.id).unwrap().unwrap().format,
            Some(VideoFormat::Long)
        );
        db.set_project_format(project.id, None).unwrap();
        assert_eq!(db.project(project.id).unwrap().unwrap().format, None);
    }

    #[test]
    fn a_project_keeps_its_own_mode_and_cap() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();
        let stored = || db.project(project.id).unwrap().unwrap();
        assert_eq!(
            (stored().production, stored().spend_cap),
            (None, SpendCap::Default),
            "a new project starts with the default cap"
        );

        db.set_project_production(project.id, Some(ProductionMode::Economy))
            .unwrap();
        assert_eq!(stored().hook_model, HookModel::Kling30, "a new video's");
        assert!(stored().opening_text, "a new video's");
        for model in HookModel::ALL {
            db.set_project_hook_model(project.id, model).unwrap();
            assert_eq!(stored().hook_model, model);
        }
        let own = SpendCap::Own(Money::from_cents(250));
        db.set_project_spend_cap(project.id, own).unwrap();
        assert_eq!(stored().production, Some(ProductionMode::Economy));
        assert_eq!(stored().spend_cap, own);
        assert_eq!(db.projects(channel.id).unwrap(), [stored()]);

        db.set_project_production(project.id, None).unwrap();
        for cap in [SpendCap::Off, SpendCap::NotOffered, SpendCap::Default] {
            db.set_project_spend_cap(project.id, cap).unwrap();
            assert_eq!((stored().production, stored().spend_cap), (None, cap));
        }
    }

    #[test]
    fn projects_from_before_default_caps_read_as_what_they_had() {
        let (db, channel) = setup();
        let mut themes = [
            theme(&channel, "The lost cosmonauts", 0),
            theme(&channel, "The last lighthouse", 1),
        ];
        db.save_themes(&themes).unwrap();
        let mut ids = Vec::new();
        for theme in &mut themes {
            let project = theme.approve(time(1_800_000_200)).unwrap();
            db.start_project(theme, &project).unwrap();
            ids.push(project.id);
        }
        // As the migration leaves them (see `migrations`): a cap the user
        // typed, and none.
        db.conn()
            .execute(
                "UPDATE video_project SET spend_cap_kind = 'own', spend_cap_micros = ?2
                 WHERE id = ?1",
                params![ids[0].to_string(), 2_500_000_i64],
            )
            .unwrap();
        db.conn()
            .execute(
                "UPDATE video_project SET spend_cap_kind = 'not_offered', spend_cap_micros = NULL
                 WHERE id = ?1",
                params![ids[1].to_string()],
            )
            .unwrap();
        assert_eq!(
            db.project(ids[0]).unwrap().unwrap().spend_cap,
            SpendCap::Own(Money::from_cents(250))
        );
        assert_eq!(
            db.project(ids[1]).unwrap().unwrap().spend_cap,
            SpendCap::NotOffered,
            "offered the default once"
        );
    }

    #[test]
    fn a_project_keeps_its_own_style_or_follows_its_channel() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();
        let stored = || db.project(project.id).unwrap().unwrap().style;
        assert_eq!(stored(), None);

        // Every choice round trips, the notes as a choice of its own.
        for choice in StyleChoice::all() {
            db.set_project_style(project.id, Some(choice)).unwrap();
            assert_eq!(stored(), Some(choice), "{choice}");
        }
        assert_eq!(db.projects(channel.id).unwrap()[0].style, stored());
        db.set_project_style(project.id, None).unwrap();
        assert_eq!(stored(), None);

        // A style this version does not know reads as the notes.
        db.conn()
            .execute("UPDATE video_project SET visual_style = 'holo-9000'", [])
            .unwrap();
        assert_eq!(stored(), Some(StyleChoice::FromNotes));
    }

    #[test]
    fn a_video_keeps_its_own_models_or_follows_its_channel() {
        let (db, channel) = setup();
        let [project, other] = ["The lost cosmonauts", "The first dog"].map(|title| {
            let mut approved = theme(&channel, title, 0);
            db.save_themes(std::slice::from_ref(&approved)).unwrap();
            let project = approved.approve(time(1_800_000_200)).unwrap();
            db.start_project(&approved, &project).unwrap();
            project
        });
        assert_eq!(db.own_models(project.id).unwrap(), VideoModels::default());
        let own = VideoModels {
            text: Some(
                bardo_domain::TextModelRef::new(
                    bardo_domain::TextProvider::Google,
                    "gemini-4-neon",
                )
                .unwrap(),
            ),
            picture: Some(
                bardo_domain::ImageModelRef::new(bardo_domain::Provider::OpenAi, "gpt-image/high")
                    .unwrap(),
            ),
            clip: Some(
                bardo_domain::ClipModelRef::new(bardo_domain::Provider::Kling, "kling-3.0/1080p")
                    .unwrap(),
            ),
            guide: Some(GuideRendererId::Cpp),
            checker: Some(bardo_domain::Checker::SameAsWriter),
        };
        db.set_own_models(project.id, &own).unwrap();
        assert_eq!(db.own_models(project.id).unwrap(), own);
        assert!(db.own_models(other.id).unwrap().is_empty());
        // One follows again, the others stay.
        assert_eq!(
            db.own_reviews(project.id).unwrap(),
            OwnReviewSwitches::default()
        );
        let reviews =
            OwnReviewSwitches::default().with(bardo_domain::ReviewKind::Script, Some(false));
        db.set_own_reviews(project.id, reviews).unwrap();
        assert_eq!(db.own_reviews(project.id).unwrap(), reviews);
        assert_eq!(
            db.own_reviews(other.id).unwrap(),
            OwnReviewSwitches::default()
        );
        let without_text = VideoModels { text: None, ..own };
        db.set_own_models(project.id, &without_text).unwrap();
        assert_eq!(db.own_models(project.id).unwrap(), without_text);

        // A provider this Bardo does not know is never read as another.
        db.conn()
            .execute_batch(
                "UPDATE video_project SET own_text_provider = 'mistral', own_text_model = 'large'",
            )
            .unwrap();
        assert!(db.own_models(project.id).is_err());
    }

    #[test]
    fn a_project_keeps_its_own_cut_settings_or_follows_its_channel() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();
        assert_eq!(db.own_cut(project.id).unwrap(), OwnCut::default());

        let own = OwnCut {
            caption_style: Some(CaptionStyle::Punch),
            caption_highlight: Some(CaptionHighlight::Off),
            transition: Some(Transition::new(TransitionKind::SlideUp, 21)),
            motion: Some(
                MotionDefault::new(
                    MotionPattern::Same(bardo_domain::MotionKind::PanLeft),
                    bardo_domain::MotionStrength::Strong,
                )
                .with_depth(true),
            ),
        };
        db.set_own_cut(project.id, &own).unwrap();
        assert_eq!(db.own_cut(project.id).unwrap(), own);
        let half = OwnCut {
            caption_style: Some(CaptionStyle::Boxed),
            ..OwnCut::default()
        };
        db.set_own_cut(project.id, &half).unwrap();
        assert_eq!(db.own_cut(project.id).unwrap(), half);
        db.set_own_cut(project.id, &OwnCut::default()).unwrap();
        assert_eq!(db.own_cut(project.id).unwrap(), OwnCut::default());

        // A code this version does not know follows the channel.
        db.set_own_cut(project.id, &own).unwrap();
        db.conn()
            .execute(
                "UPDATE video_project SET own_caption_style = 'neon', own_motion = 'spin'",
                [],
            )
            .unwrap();
        let read = db.own_cut(project.id).unwrap();
        assert_eq!(read.caption_style, None);
        assert_eq!(read.motion, None);
        assert_eq!(read.transition, own.transition);
        // A video not found holds nothing of its own.
        assert_eq!(
            db.own_cut(VideoProjectId::new()).unwrap(),
            OwnCut::default()
        );
    }

    #[test]
    fn a_project_keeps_its_own_length_or_follows_its_format() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();
        let stored = || db.project(project.id).unwrap().unwrap();
        assert_eq!(stored().length, None);

        db.set_project_length(project.id, Some(VideoLength::Minutes3))
            .unwrap();
        assert_eq!(stored().length, Some(VideoLength::Minutes3));
        assert_eq!(db.projects(channel.id).unwrap(), [stored()]);

        db.set_project_length(project.id, None).unwrap();
        assert_eq!(stored().length, None);
    }

    #[test]
    fn a_project_keeps_its_own_persona_until_the_persona_is_gone() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();

        let narrator = bardo_domain::Persona::defaults(channel.owner).remove(0);
        bardo_domain::PersonaRepository::save(&db, &narrator).unwrap();
        db.set_project_persona(project.id, Some(narrator.id))
            .unwrap();
        assert_eq!(
            db.project(project.id).unwrap().unwrap().persona,
            Some(narrator.id)
        );

        db.set_project_persona(project.id, None).unwrap();
        assert_eq!(db.project(project.id).unwrap().unwrap().persona, None);

        db.set_project_persona(project.id, Some(narrator.id))
            .unwrap();
        db.conn()
            .execute(
                "DELETE FROM persona WHERE id = ?1",
                [narrator.id.to_string()],
            )
            .unwrap();
        assert_eq!(
            db.project(project.id).unwrap().unwrap().persona,
            None,
            "falls back to the channel's persona"
        );
    }

    #[test]
    fn a_project_cannot_point_at_a_persona_that_does_not_exist() {
        let (db, channel) = setup();
        let mut approved = theme(&channel, "The lost cosmonauts", 0);
        db.save_themes(std::slice::from_ref(&approved)).unwrap();
        let project = approved.approve(time(1_800_000_200)).unwrap();
        db.start_project(&approved, &project).unwrap();
        assert!(
            db.set_project_persona(project.id, Some(PersonaId::new()))
                .is_err()
        );
    }

    #[test]
    fn a_half_ranked_row_is_rejected() {
        let (db, channel) = setup();
        let saved = theme(&channel, "A", 0);
        db.save_themes(std::slice::from_ref(&saved)).unwrap();
        let result = db.conn().execute(
            "UPDATE theme SET fit_score = 50 WHERE id = ?1",
            [saved.id.to_string()],
        );
        assert!(result.is_err(), "the schema refuses a partial ranking");
    }
}
