use bardo_domain::{
    Channel, ChannelDetails, ChannelDraft, ChannelId, ChannelRepository, Checker, ClipFit,
    ClipModelRef, Finish, Graphics, ImageModelRef, MotionDefault, PersonaId, ProfileId, ProjectId,
    Provider, RepositoryError, ResearchDepth, ReviewSwitches, StretchLimit, StyleChoice,
    TextModelRef, TextProvider, Transition, TransitionKind, VideoSettings,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Database, boxed};

const SELECT_CHANNEL: &str = "SELECT id, profile_id, name, niche, aesthetic_notes, language, \
     country, default_persona_id, clip_provider, clip_model, caption_style, transition, \
     transition_frames, video_format, motion, motion_strength, caption_highlight, thumbnail_look, \
     take_provider, take_model, production_mode, visual_style, clip_fit, \
     clip_stretch_percent, owner_project_id, research_depth, finish, graphics, \
     picture_provider, picture_model, clip_drafts, propose_composed, text_provider, text_model, \
     checker, reviews, propose_custom, motion_depth, propose_maps FROM channel";

/// A channel row before its themes are attached.
struct ChannelRow {
    id: String,
    profile_id: String,
    project_id: String,
    default_persona: Option<String>,
    clip_model: (Option<String>, Option<String>),
    take_model: (Option<String>, Option<String>),
    picture_model: (Option<String>, Option<String>),
    text_model: (Option<String>, Option<String>),
    checker: Option<String>,
    reviews: String,
    caption_style: String,
    caption_highlight: String,
    thumbnail_look: String,
    transition: (String, i64),
    format: String,
    motion: (String, String, bool),
    production: String,
    style: String,
    clip_fit: String,
    stretch_limit: u32,
    clip_drafts: bool,
    propose_composed: bool,
    propose_custom: bool,
    propose_maps: bool,
    research_depth: Option<String>,
    finish: String,
    graphics: String,
    draft: ChannelDraft,
}

impl ChannelRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<(Self, String, String)> {
        Ok((
            Self {
                id: row.get(0)?,
                profile_id: row.get(1)?,
                project_id: row.get(24)?,
                default_persona: row.get(7)?,
                clip_model: (row.get(8)?, row.get(9)?),
                take_model: (row.get(18)?, row.get(19)?),
                picture_model: (row.get(28)?, row.get(29)?),
                text_model: (row.get(32)?, row.get(33)?),
                checker: row.get(34)?,
                reviews: row.get(35)?,
                caption_style: row.get(10)?,
                caption_highlight: row.get(16)?,
                thumbnail_look: row.get(17)?,
                transition: (row.get(11)?, row.get(12)?),
                format: row.get(13)?,
                motion: (row.get(14)?, row.get(15)?, row.get(37)?),
                production: row.get(20)?,
                style: row.get(21)?,
                clip_fit: row.get(22)?,
                stretch_limit: row.get(23)?,
                clip_drafts: row.get(30)?,
                propose_composed: row.get(31)?,
                propose_custom: row.get(36)?,
                propose_maps: row.get(38)?,
                research_depth: row.get(25)?,
                finish: row.get(26)?,
                graphics: row.get(27)?,
                draft: ChannelDraft {
                    name: row.get(2)?,
                    niche: row.get(3)?,
                    aesthetic_notes: row.get(4)?,
                    ..ChannelDraft::default()
                },
            },
            row.get(5)?,
            row.get(6)?,
        ))
    }

    /// Rebuilds the channel through domain validation, so a row edited
    /// outside the app cannot smuggle in an invalid channel.
    fn into_channel(
        self,
        conn: &Connection,
        language: &str,
        country: &str,
    ) -> Result<Channel, RepositoryError> {
        let themes = themes(conn, &self.id).map_err(boxed)?;
        let id = ChannelId::from(Uuid::parse_str(&self.id).map_err(boxed)?);
        let owner = ProfileId::from(Uuid::parse_str(&self.profile_id).map_err(boxed)?);
        let project = ProjectId::from(Uuid::parse_str(&self.project_id).map_err(boxed)?);
        Ok(Channel {
            id,
            owner,
            project,
            details: self.into_details(language, country, themes)?,
        })
    }

    /// The settings the row holds, through domain validation.
    fn into_details(
        self,
        language: &str,
        country: &str,
        themes: Vec<String>,
    ) -> Result<ChannelDetails, RepositoryError> {
        let mut draft = self.draft;
        draft.language = language.parse().map_err(boxed)?;
        draft.country = country.parse().map_err(boxed)?;
        draft.themes = themes;
        draft.default_persona = self
            .default_persona
            .map(|id| Uuid::parse_str(&id).map(PersonaId::from))
            .transpose()
            .map_err(boxed)?;
        draft.clip_model = clip_model(self.clip_model)?;
        draft.take_model = clip_model(self.take_model)?;
        draft.picture_model = picture_model(self.picture_model)?;
        draft.text_model = text_model(self.text_model)?;
        draft.checker = checker(self.checker)?;
        draft.reviews = ReviewSwitches::from_codes(&self.reviews);
        draft.caption_style = self.caption_style.parse().map_err(boxed)?;
        draft.caption_highlight = self.caption_highlight.parse().map_err(boxed)?;
        draft.thumbnail_look = self.thumbnail_look.parse().map_err(boxed)?;
        draft.format = self.format.parse().map_err(boxed)?;
        let (pattern, strength, depth) = &self.motion;
        draft.motion = MotionDefault::new(
            pattern.parse().map_err(boxed)?,
            strength.parse().map_err(boxed)?,
        )
        .with_depth(*depth);
        draft.production = self.production.parse().map_err(boxed)?;
        // A style of a newer Bardo reads as the notes: the channel still
        // opens.
        draft.style = StyleChoice::from_code(&self.style);
        draft.clip_fit = ClipFit::from_code(&self.clip_fit);
        draft.stretch_limit = StretchLimit::new(self.stretch_limit);
        draft.clip_drafts = self.clip_drafts;
        draft.propose_composed = Some(self.propose_composed);
        draft.propose_custom = Some(self.propose_custom);
        draft.propose_maps = Some(self.propose_maps);
        // A depth of a newer Bardo follows the profile's.
        draft.research_depth = self
            .research_depth
            .as_deref()
            .and_then(ResearchDepth::from_code);
        // A finish of a newer Bardo grades nothing.
        draft.finish = Finish::from_code(&self.finish).unwrap_or_default();
        // Graphics of a newer Bardo (a type pair this one does not ship), or
        // none yet, read as the first starting graphics.
        draft.graphics = Some(Graphics::from_json(&self.graphics).unwrap_or_default());
        let (kind, frames) = self.transition;
        draft.transition = Transition::new(
            kind.parse::<TransitionKind>().map_err(boxed)?,
            u32::try_from(frames).map_err(boxed)?,
        );
        ChannelDetails::validate(draft).map_err(|errors| boxed(InvalidRow(format!("{errors:?}"))))
    }
}

/// A video's own settings (#341): the channel's columns, read as a
/// channel's are, with no themes. A video keeps no research depth of its
/// own: its dossier follows its channel's, or the profile's.
const SELECT_SETTINGS: &str = "SELECT project_id, project_id, name, niche, aesthetic_notes, \
     language, country, default_persona_id, clip_provider, clip_model, caption_style, \
     transition, transition_frames, video_format, motion, motion_strength, caption_highlight, \
     thumbnail_look, take_provider, take_model, production_mode, visual_style, clip_fit, \
     clip_stretch_percent, project_id, NULL, finish, graphics, picture_provider, picture_model, \
     clip_drafts, propose_composed, text_provider, text_model, checker, reviews, \
     propose_custom, motion_depth, propose_maps, angle \
     FROM video_settings WHERE project_id = ?1";

/// The settings `video` holds itself, if any.
pub(crate) fn video_settings(
    conn: &Connection,
    video: &str,
) -> Result<Option<VideoSettings>, RepositoryError> {
    let row = conn
        .query_row(SELECT_SETTINGS, [video], |row| {
            Ok((ChannelRow::read(row)?, row.get::<_, String>(39)?))
        })
        .optional()
        .map_err(boxed)?;
    row.map(|((row, language, country), angle)| {
        Ok(VideoSettings {
            angle,
            details: row.into_details(&language, &country, Vec::new())?,
        })
    })
    .transpose()
}

/// Saves the settings `video` holds itself (its themes are not kept).
pub(crate) fn save_video_settings(
    conn: &Connection,
    video: &str,
    settings: &VideoSettings,
) -> Result<(), RepositoryError> {
    let details = &settings.details;
    conn.execute(
        "INSERT OR REPLACE INTO video_settings (project_id, angle, name, niche, aesthetic_notes,
             language, country, default_persona_id, clip_provider, clip_model, caption_style,
             transition, transition_frames, video_format, motion, motion_strength,
             caption_highlight, thumbnail_look, take_provider, take_model, production_mode,
             visual_style, clip_fit, clip_stretch_percent, finish, graphics, picture_provider,
             picture_model, clip_drafts, propose_composed, text_provider, text_model,
             checker, reviews, propose_custom, motion_depth, propose_maps)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                 ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33,
                 ?34, ?35, ?36, ?37)",
        params![
            video,
            settings.angle,
            details.name(),
            details.niche(),
            details.aesthetic_notes(),
            details.language().code(),
            details.country().code(),
            details.default_persona().map(|id| id.to_string()),
            details.clip_model().map(|model| model.provider().code()),
            details.clip_model().map(ClipModelRef::model),
            details.caption_style().code(),
            details.transition().kind.code(),
            details.transition().frames(),
            details.format().code(),
            details.motion().pattern.code(),
            details.motion().strength.code(),
            details.caption_highlight().code(),
            details.thumbnail_look().code(),
            details.take_model().map(|model| model.provider().code()),
            details.take_model().map(ClipModelRef::model),
            details.production().code(),
            details.style().code(),
            details.clip_fit().code(),
            details.stretch_limit().percent(),
            details.finish().code(),
            details.graphics().to_json(),
            details.picture_model().map(|model| model.provider().code()),
            details.picture_model().map(ImageModelRef::model),
            details.clip_drafts(),
            details.propose_composed(),
            details.text_model().map(|model| model.provider().code()),
            details.text_model().map(TextModelRef::model),
            details.checker().map(Checker::to_string),
            details.reviews().codes(),
            details.propose_custom(),
            details.motion().depth,
            details.propose_maps(),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("stored channel is invalid: {0}")]
struct InvalidRow(String);

/// A video model as stored: provider and model, both or neither.
pub(crate) fn clip_model(
    (provider, model): (Option<String>, Option<String>),
) -> Result<Option<ClipModelRef>, RepositoryError> {
    match (provider, model) {
        (Some(provider), Some(model)) => {
            let provider: Provider = provider.parse().map_err(boxed)?;
            ClipModelRef::new(provider, &model).map(Some).map_err(boxed)
        }
        (None, None) => Ok(None),
        _ => Err(boxed(InvalidRow(
            "a video model without its provider".into(),
        ))),
    }
}

/// A picture model as stored (#573): provider and model, both or neither.
pub(crate) fn picture_model(
    (provider, model): (Option<String>, Option<String>),
) -> Result<Option<ImageModelRef>, RepositoryError> {
    match (provider, model) {
        (Some(provider), Some(model)) => {
            let provider: Provider = provider.parse().map_err(boxed)?;
            ImageModelRef::new(provider, &model)
                .map(Some)
                .map_err(boxed)
        }
        (None, None) => Ok(None),
        _ => Err(boxed(InvalidRow(
            "a picture model without its provider".into(),
        ))),
    }
}

/// A text model as stored (#607): provider and model, both or neither. A
/// provider this Bardo does not know is refused, never read as Claude: the
/// text would go to a provider the user did not pick for it.
pub(crate) fn text_model(
    (provider, model): (Option<String>, Option<String>),
) -> Result<Option<TextModelRef>, RepositoryError> {
    match (provider, model) {
        (Some(code), Some(model)) => {
            let provider = TextProvider::ALL
                .into_iter()
                .find(|provider| provider.code() == code)
                .ok_or_else(|| boxed(InvalidRow(format!("an unknown text provider: {code}"))))?;
            TextModelRef::new(provider, &model).map(Some).map_err(boxed)
        }
        (None, None) => Ok(None),
        _ => Err(boxed(InvalidRow(
            "a text model without its provider".into(),
        ))),
    }
}

/// Who does the AI checks, as stored (#787). One this Bardo cannot read is
/// refused, as an unknown text provider is.
pub(crate) fn checker(saved: Option<String>) -> Result<Option<Checker>, RepositoryError> {
    saved
        .map(|text| text.parse())
        .transpose()
        .map_err(|error: bardo_domain::InvalidChecker| boxed(error))
}

fn themes(conn: &Connection, channel_id: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached("SELECT theme FROM channel_theme WHERE channel_id = ?1 ORDER BY position")?
        .query_map([channel_id], |row| row.get(0))?
        .collect()
}

impl ChannelRepository for Database {
    fn list(&self, owner: ProfileId) -> Result<Vec<Channel>, RepositoryError> {
        let conn = self.conn();
        let rows = conn
            .prepare(&format!(
                "{SELECT_CHANNEL} WHERE profile_id = ?1 ORDER BY name COLLATE NOCASE, rowid"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], ChannelRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(row, language, country)| row.into_channel(&conn, &language, &country))
            .collect()
    }

    fn get(&self, id: ChannelId) -> Result<Option<Channel>, RepositoryError> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("{SELECT_CHANNEL} WHERE id = ?1"),
                [id.to_string()],
                ChannelRow::read,
            )
            .optional()
            .map_err(boxed)?;
        row.map(|(row, language, country)| row.into_channel(&conn, &language, &country))
            .transpose()
    }

    fn save(&self, channel: &Channel) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let id = channel.id.to_string();
        let details = &channel.details;
        tx.execute(
            "INSERT INTO channel (id, profile_id, name, niche, aesthetic_notes, language, country,
                                  default_persona_id, clip_provider, clip_model, caption_style,
                                  transition, transition_frames, video_format, motion,
                                  motion_strength, caption_highlight, thumbnail_look,
                                  take_provider, take_model, production_mode, visual_style,
                                  clip_fit, clip_stretch_percent, owner_project_id,
                                  research_depth, finish, graphics, picture_provider,
                                  picture_model, clip_drafts, propose_composed,
                                  text_provider, text_model, checker, reviews,
                                  propose_custom, motion_depth, propose_maps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32,
                     ?33, ?34, ?35, ?36, ?37, ?38, ?39)
             ON CONFLICT (id) DO UPDATE SET
                 owner_project_id = excluded.owner_project_id,
                 name = excluded.name,
                 niche = excluded.niche,
                 aesthetic_notes = excluded.aesthetic_notes,
                 language = excluded.language,
                 country = excluded.country,
                 default_persona_id = excluded.default_persona_id,
                 clip_provider = excluded.clip_provider,
                 clip_model = excluded.clip_model,
                 caption_style = excluded.caption_style,
                 transition = excluded.transition,
                 transition_frames = excluded.transition_frames,
                 video_format = excluded.video_format,
                 motion = excluded.motion,
                 motion_strength = excluded.motion_strength,
                 motion_depth = excluded.motion_depth,
                 caption_highlight = excluded.caption_highlight,
                 thumbnail_look = excluded.thumbnail_look,
                 take_provider = excluded.take_provider,
                 take_model = excluded.take_model,
                 production_mode = excluded.production_mode,
                 visual_style = excluded.visual_style,
                 clip_fit = excluded.clip_fit,
                 clip_stretch_percent = excluded.clip_stretch_percent,
                 research_depth = excluded.research_depth,
                 finish = excluded.finish,
                 graphics = excluded.graphics,
                 picture_provider = excluded.picture_provider,
                 picture_model = excluded.picture_model,
                 clip_drafts = excluded.clip_drafts,
                 propose_composed = excluded.propose_composed,
                 text_provider = excluded.text_provider,
                 text_model = excluded.text_model,
                 checker = excluded.checker,
                 reviews = excluded.reviews,
                 propose_custom = excluded.propose_custom,
                 propose_maps = excluded.propose_maps,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![
                id,
                channel.owner.to_string(),
                details.name(),
                details.niche(),
                details.aesthetic_notes(),
                details.language().code(),
                details.country().code(),
                details.default_persona().map(|id| id.to_string()),
                details.clip_model().map(|model| model.provider().code()),
                details.clip_model().map(ClipModelRef::model),
                details.caption_style().code(),
                details.transition().kind.code(),
                details.transition().frames(),
                details.format().code(),
                details.motion().pattern.code(),
                details.motion().strength.code(),
                details.caption_highlight().code(),
                details.thumbnail_look().code(),
                details.take_model().map(|model| model.provider().code()),
                details.take_model().map(ClipModelRef::model),
                details.production().code(),
                details.style().code(),
                details.clip_fit().code(),
                details.stretch_limit().percent(),
                channel.project.to_string(),
                details.research_depth().map(ResearchDepth::code),
                details.finish().code(),
                details.graphics().to_json(),
                details.picture_model().map(|model| model.provider().code()),
                details.picture_model().map(ImageModelRef::model),
                details.clip_drafts(),
                details.propose_composed(),
                details.text_model().map(|model| model.provider().code()),
                details.text_model().map(TextModelRef::model),
                details.checker().map(Checker::to_string),
                details.reviews().codes(),
                details.propose_custom(),
                details.motion().depth,
                details.propose_maps(),
            ],
        )
        .map_err(boxed)?;
        tx.execute("DELETE FROM channel_theme WHERE channel_id = ?1", [&id])
            .map_err(boxed)?;
        for (position, theme) in details.themes().iter().enumerate() {
            tx.execute(
                "INSERT INTO channel_theme (channel_id, position, theme) VALUES (?1, ?2, ?3)",
                params![id, position as i64, theme],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{
        CaptionStyle, ContentLanguage, Country, ProfileRepository, UiLanguage, UserProfile,
    };

    use super::*;

    fn database_with_profile() -> (Database, ProfileId) {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        (db, profile.id)
    }

    fn channel(db: &Database, owner: ProfileId, name: &str) -> Channel {
        let details = ChannelDetails::validate(ChannelDraft {
            name: name.into(),
            niche: "space history".into(),
            themes: vec!["Apollo".into(), "Cold War".into()],
            aesthetic_notes: "dark, archival".into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            default_persona: None,
            clip_model: Some(
                ClipModelRef::new(Provider::Higgsfield, "kling-video/v2.6/pro/image-to-video")
                    .unwrap(),
            ),
            take_model: Some(
                ClipModelRef::new(Provider::Higgsfield, "bytedance/seedance-2.5/video-edit")
                    .unwrap(),
            ),
            text_model: Some(TextModelRef::new(TextProvider::OpenAi, "gpt-6.3-astra").unwrap()),
            checker: Some(Checker::Model(
                TextModelRef::new(TextProvider::Google, "gemini-helium").unwrap(),
            )),
            reviews: ReviewSwitches::default().with(bardo_domain::ReviewKind::Script, true),
            picture_model: Some(
                ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-sunburst/high").unwrap(),
            ),
            caption_style: CaptionStyle::Boxed,
            caption_highlight: bardo_domain::CaptionHighlight::Green,
            thumbnail_look: bardo_domain::ThumbnailLook::Yellow,
            transition: Transition::new(TransitionKind::SlideLeft, 24),
            format: bardo_domain::VideoFormat::Long,
            motion: MotionDefault::new(
                bardo_domain::MotionPattern::Same(bardo_domain::MotionKind::ZoomOut),
                bardo_domain::MotionStrength::Subtle,
            )
            .with_depth(true),
            production: bardo_domain::ProductionMode::Premium,
            style: StyleChoice::Catalog(bardo_domain::VisualStyle::Watercolor),
            clip_fit: ClipFit::Cover,
            stretch_limit: StretchLimit::new(25),
            clip_drafts: true,
            research_depth: Some(ResearchDepth::Exhaustive),
            finish: Finish::Documentary,
            graphics: Some(bardo_domain::STARTING_GRAPHICS[5].graphics),
            propose_composed: Some(true),
            propose_custom: Some(true),
            propose_maps: Some(true),
        })
        .unwrap();
        Channel::new(owner, crate::project::test_project(db, owner), details)
    }

    #[test]
    fn saved_channel_is_read_back_with_every_field() {
        let (db, owner) = database_with_profile();
        let saved = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &saved).unwrap();

        assert_eq!(db.get(saved.id).unwrap(), Some(saved.clone()));
        assert_eq!(db.list(owner).unwrap(), [saved]);
    }

    #[test]
    fn a_channel_from_before_formats_makes_long_videos() {
        let (db, owner) = database_with_profile();
        let short = Channel::new(
            owner,
            crate::project::test_project(&db, owner),
            ChannelDetails::validate(ChannelDraft {
                name: "Shorts".into(),
                ..ChannelDraft::default()
            })
            .unwrap(),
        );
        ChannelRepository::save(&db, &short).unwrap();
        assert_eq!(
            db.get(short.id).unwrap().unwrap().details.format(),
            bardo_domain::VideoFormat::Short
        );

        // A row as an older version wrote it, with no format of its own.
        let old = ChannelId::new();
        db.conn()
            .execute(
                "INSERT INTO channel (id, profile_id, name, niche, aesthetic_notes, language, country,
                                      owner_project_id)
                 VALUES (?1, ?2, 'Old', '', '', ?3, ?4, ?5)",
                params![
                    old.to_string(),
                    owner.to_string(),
                    ContentLanguage::English.code(),
                    Country::UnitedStates.code(),
                    short.project.to_string(),
                ],
            )
            .unwrap();
        assert_eq!(
            db.get(old).unwrap().unwrap().details.format(),
            bardo_domain::VideoFormat::Long
        );
        // Composed scenes are proposed to no channel from before them.
        assert!(!db.get(old).unwrap().unwrap().details.propose_composed());
        assert!(!db.get(old).unwrap().unwrap().details.propose_custom());
        assert!(!db.get(old).unwrap().unwrap().details.propose_maps());
        // And with still stills, as its cuts had.
        assert_eq!(
            db.get(old).unwrap().unwrap().details.motion(),
            MotionDefault::still()
        );
        // And every scene animated with its clip model, as before modes.
        assert_eq!(
            db.get(old).unwrap().unwrap().details.production(),
            bardo_domain::ProductionMode::ChannelModel
        );
        // And a clip a little short of its scene stretched to fit, by up
        // to 40%, and a fit this version does not know read the same way.
        assert_eq!(
            db.get(old).unwrap().unwrap().details.clip_stretch(),
            Some(StretchLimit::DEFAULT)
        );
        db.conn()
            .execute(
                "UPDATE channel SET clip_fit = 'warp' WHERE id = ?1",
                [old.to_string()],
            )
            .unwrap();
        assert_eq!(
            db.get(old).unwrap().unwrap().details.clip_fit(),
            ClipFit::default()
        );
        // And its look from the aesthetic notes, as before styles.
        assert_eq!(
            db.get(old).unwrap().unwrap().details.style(),
            StyleChoice::FromNotes
        );
        // A style this version does not know reads as the notes too.
        db.conn()
            .execute(
                "UPDATE channel SET visual_style = 'holo-9000' WHERE id = ?1",
                [old.to_string()],
            )
            .unwrap();
        assert_eq!(
            db.get(old).unwrap().unwrap().details.style(),
            StyleChoice::FromNotes
        );
        assert_eq!(
            db.get(short.id).unwrap().unwrap().details.production(),
            bardo_domain::ProductionMode::AnimatedHook
        );
        // And captions that light no word, as its cuts had.
        assert_eq!(
            db.get(old).unwrap().unwrap().details.caption_highlight(),
            bardo_domain::CaptionHighlight::Off
        );
        assert_eq!(
            db.get(short.id)
                .unwrap()
                .unwrap()
                .details
                .caption_highlight(),
            bardo_domain::CaptionHighlight::Yellow
        );
    }

    #[test]
    fn unknown_channel_is_none() {
        let (db, _) = database_with_profile();
        assert_eq!(db.get(ChannelId::new()).unwrap(), None);
    }

    #[test]
    fn saving_again_updates_fields_and_replaces_themes() {
        let (db, owner) = database_with_profile();
        let mut saved = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &saved).unwrap();

        saved.details = ChannelDetails::validate(ChannelDraft {
            name: "Space Files".into(),
            themes: vec!["Mars".into()],
            ..ChannelDraft::from(&saved.details)
        })
        .unwrap();
        ChannelRepository::save(&db, &saved).unwrap();

        assert_eq!(db.list(owner).unwrap(), [saved]);
    }

    #[test]
    fn list_is_ordered_by_name_ignoring_case_and_scoped_to_the_owner() {
        let (db, owner) = database_with_profile();
        let other = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &other).unwrap();

        for name in ["beta", "Alpha", "Gamma"] {
            ChannelRepository::save(&db, &channel(&db, owner, name)).unwrap();
        }
        ChannelRepository::save(&db, &channel(&db, other.id, "Not mine")).unwrap();

        let names: Vec<_> = db
            .list(owner)
            .unwrap()
            .into_iter()
            .map(|c| c.details.name().to_owned())
            .collect();
        assert_eq!(names, ["Alpha", "beta", "Gamma"]);
    }

    #[test]
    fn every_row_carries_its_owner() {
        let (db, owner) = database_with_profile();
        let saved = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &saved).unwrap();

        let stored: String = db
            .conn()
            .query_row(
                "SELECT profile_id FROM channel WHERE id = ?1",
                [saved.id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, owner.to_string());
    }

    #[test]
    fn a_channel_needs_an_existing_profile() {
        let (other, owner) = database_with_profile();
        let mut orphan = channel(&other, owner, "Orphan");
        orphan.owner = ProfileId::new();
        let db = Database::open_in_memory().unwrap();
        assert!(ChannelRepository::save(&db, &orphan).is_err());
    }

    #[test]
    fn duplicate_names_for_one_owner_are_rejected_by_the_schema() {
        let (db, owner) = database_with_profile();
        ChannelRepository::save(&db, &channel(&db, owner, "Space Archives")).unwrap();
        assert!(ChannelRepository::save(&db, &channel(&db, owner, "SPACE ARCHIVES")).is_err());
    }

    #[test]
    fn a_failed_save_leaves_the_previous_version() {
        let (db, owner) = database_with_profile();
        let original = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &original).unwrap();
        ChannelRepository::save(&db, &channel(&db, owner, "Taken")).unwrap();

        let mut renamed = original.clone();
        renamed.details = ChannelDetails::validate(ChannelDraft {
            name: "Taken".into(),
            themes: vec![],
            ..ChannelDraft::from(&original.details)
        })
        .unwrap();
        assert!(ChannelRepository::save(&db, &renamed).is_err());

        assert_eq!(db.get(original.id).unwrap(), Some(original));
    }

    #[test]
    fn channels_survive_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let profile = UserProfile::new(UiLanguage::PtBr);
        let saved = {
            let db = Database::open(&path).unwrap();
            ProfileRepository::save(&db, &profile).unwrap();
            let saved = channel(&db, profile.id, "Arquivos do Espaço");
            ChannelRepository::save(&db, &saved).unwrap();
            saved
        };

        let reopened = Database::open(&path).unwrap();
        assert_eq!(reopened.list(profile.id).unwrap(), [saved]);
    }

    #[test]
    fn a_row_with_an_unknown_country_fails_to_load_instead_of_guessing() {
        let (db, owner) = database_with_profile();
        let saved = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &saved).unwrap();
        db.conn()
            .execute("UPDATE channel SET country = 'ZZ'", [])
            .unwrap();

        assert!(db.get(saved.id).is_err());
    }

    #[test]
    fn a_finish_of_a_newer_bardo_reads_as_none_and_older_channels_have_none() {
        let (db, owner) = database_with_profile();
        let saved = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &saved).unwrap();
        assert_eq!(
            db.get(saved.id).unwrap().unwrap().details.finish(),
            Finish::Documentary
        );
        let default: String = db
            .conn()
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('channel') WHERE name = 'finish'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(default, "'none'");
        db.conn()
            .execute("UPDATE channel SET finish = 'sepia'", [])
            .unwrap();
        assert_eq!(
            db.get(saved.id).unwrap().unwrap().details.finish(),
            Finish::None
        );
    }

    #[test]
    fn a_channels_graphics_are_kept_and_a_newer_bardos_read_as_the_first() {
        let (db, owner) = database_with_profile();
        let saved = channel(&db, owner, "Space Archives");
        ChannelRepository::save(&db, &saved).unwrap();
        let read = db.get(saved.id).unwrap().unwrap();
        assert_eq!(
            read.details.graphics(),
            bardo_domain::STARTING_GRAPHICS[5].graphics
        );
        assert_eq!(read, saved);
        db.conn()
            .execute(
                "UPDATE channel SET graphics = replace(graphics, 'clean', 'gothic')",
                [],
            )
            .unwrap();
        assert_eq!(
            db.get(saved.id).unwrap().unwrap().details.graphics(),
            Graphics::default()
        );
    }

    #[test]
    fn the_migration_gives_each_channel_and_loose_video_its_starting_graphics() {
        let migration = include_str!("../migrations/0116_composed_scenes.sql");
        let start = migration.find("CREATE TEMP TABLE").unwrap();
        let end = migration.find("DROP TABLE starting_graphics;").unwrap();
        let assign = &migration[start..end + "DROP TABLE starting_graphics;".len()];
        let (db, owner) = database_with_profile();
        let mut made = Vec::new();
        for index in 0..10 {
            let channel = channel(&db, owner, &format!("Channel {index}"));
            ChannelRepository::save(&db, &channel).unwrap();
            made.push(channel.id);
        }
        // A second profile counts its own channels.
        let other = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &other).unwrap();
        let theirs = channel(&db, other.id, "Theirs");
        ChannelRepository::save(&db, &theirs).unwrap();
        db.conn()
            .execute_batch(&format!("UPDATE channel SET graphics = ''; {assign}"))
            .unwrap();
        let graphics = |id| db.get(id).unwrap().unwrap().details.graphics();
        // Every entry was in Poster when the migration ran; the catalog
        // moved some onto other type pairs since (#504).
        let as_then = |graphics: Graphics| Graphics {
            type_pair: bardo_domain::TypePair::Poster,
            ..graphics
        };
        let starting = |index: usize| as_then(bardo_domain::STARTING_GRAPHICS[index].graphics);
        for (index, id) in made.iter().enumerate() {
            let expected = if index < 8 {
                starting(index)
            } else {
                starting(0)
            };
            assert_eq!(graphics(*id), expected, "channel {index}");
        }
        assert_eq!(graphics(theirs.id), starting(0));
        // Every text is the catalog's own.
        let texts: Vec<String> = db
            .conn()
            .prepare("SELECT DISTINCT graphics FROM channel")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for text in texts {
            assert!(
                bardo_domain::STARTING_GRAPHICS
                    .iter()
                    .any(|start| as_then(start.graphics).to_json() == text),
                "{text}"
            );
        }
    }
}
