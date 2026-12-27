use bardo_domain::{
    AdPostReview, Export, ExportRepository, Network, NetworkAccountId, ProfileId, RenderId,
    RepositoryError, VideoMetadata, VideoMetadataDraft, VideoProjectId,
};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::script::{generation, insert_generation};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

/// Tags and titles hold no line breaks, so they are kept one per line.
fn lines_text(lines: &[String]) -> String {
    lines.join("\n")
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

impl ExportRepository for Database {
    fn video_metadata(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<VideoMetadata>, RepositoryError> {
        let conn = self.conn();
        let rows = conn
            .prepare(
                "SELECT network, profile_id, title, description, tags, generation_id, edited,
                        updated_at, titles
                 FROM video_metadata WHERE project_id = ?1",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, bool>(6)?,
                            row.get::<_, i64>(7)?,
                            row.get::<_, String>(8)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(boxed)?;
        let mut metadata = rows
            .into_iter()
            .map(
                |(
                    network,
                    owner,
                    title,
                    description,
                    tags,
                    generation_id,
                    edited,
                    updated_at,
                    titles,
                )| {
                    let network: Network = network.parse().map_err(boxed)?;
                    Ok(VideoMetadata::restore(
                        project,
                        ProfileId::from(uuid(&owner)?),
                        network,
                        VideoMetadataDraft {
                            title,
                            description,
                            tags: lines_of(&tags),
                        },
                        generation(&conn, &generation_id)?,
                        edited,
                        from_unix_millis(updated_at),
                    )
                    .offering(lines_of(&titles)))
                },
            )
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        metadata.sort_by_key(|metadata| metadata.network);
        Ok(metadata)
    }

    fn save_video_metadata(&self, metadata: &[VideoMetadata]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for one in metadata {
            insert_generation(&tx, one.generation())?;
            tx.execute(
                "INSERT INTO video_metadata (project_id, network, profile_id, title, description,
                                             tags, generation_id, edited, updated_at,
                                             titles)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT (project_id, network) DO UPDATE SET
                     title = excluded.title,
                     description = excluded.description,
                     tags = excluded.tags,
                     generation_id = excluded.generation_id,
                     edited = excluded.edited,
                     updated_at = excluded.updated_at,
                     titles = excluded.titles",
                params![
                    one.project.to_string(),
                    one.network.code(),
                    one.owner.to_string(),
                    one.title(),
                    one.description(),
                    lines_text(one.tags()),
                    one.generation().id.to_string(),
                    one.is_edited(),
                    to_unix_millis(one.updated_at),
                    lines_text(one.titles()),
                ],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn favor_title(&self, metadata: &VideoMetadata, title: &str) -> Result<bool, RepositoryError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE video_metadata SET title = ?1
                 WHERE project_id = ?2 AND network = ?3 AND generation_id = ?4 AND edited = 0",
                params![
                    title,
                    metadata.project.to_string(),
                    metadata.network.code(),
                    metadata.generation().id.to_string(),
                ],
            )
            .map_err(boxed)?;
        Ok(changed > 0)
    }

    fn exports(&self, project: VideoProjectId) -> Result<Vec<Export>, RepositoryError> {
        let conn = self.conn();
        let rows = conn
            .prepare(
                "SELECT network, profile_id, account_id, package, video_file, render_id, post,
                        exported_at
                 FROM export WHERE project_id = ?1",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                            row.get::<_, i64>(7)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(boxed)?;
        let mut exports = rows
            .into_iter()
            .map(
                |(network, owner, account, package, video_file, render, post, exported_at)| {
                    Ok(Export {
                        project,
                        owner: ProfileId::from(uuid(&owner)?),
                        network: network.parse().map_err(boxed)?,
                        account: NetworkAccountId::from(uuid(&account)?),
                        package,
                        video_file,
                        render: RenderId::from(uuid(&render)?),
                        post,
                        exported_at: from_unix_millis(exported_at),
                    })
                },
            )
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        exports.sort_by_key(|export| export.network);
        Ok(exports)
    }

    fn save_export(&self, export: &Export) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO export (project_id, network, profile_id, account_id, package,
                                     video_file, render_id, post, exported_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (project_id, network) DO UPDATE SET
                     account_id = excluded.account_id,
                     package = excluded.package,
                     video_file = excluded.video_file,
                     render_id = excluded.render_id,
                     post = excluded.post,
                     exported_at = excluded.exported_at",
                params![
                    export.project.to_string(),
                    export.network.code(),
                    export.owner.to_string(),
                    export.account.to_string(),
                    export.package,
                    export.video_file,
                    export.render.to_string(),
                    export.post,
                    to_unix_millis(export.exported_at),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn export_ad_review(
        &self,
        project: VideoProjectId,
        network: Network,
    ) -> Result<Option<AdPostReview>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                "SELECT disclosure, acknowledged FROM export_ad_review
                 WHERE project_id = ?1 AND network = ?2",
                params![project.to_string(), network.code()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(boxed)?;
        Ok(row.map(|(disclosure, acknowledged)| AdPostReview {
            disclosure: crate::ad_review::disclosure_of(&disclosure),
            sponsors: Vec::new(),
            acknowledged: crate::ad_review::lines_of(&acknowledged),
        }))
    }

    fn save_export_ad_review(
        &self,
        project: VideoProjectId,
        network: Network,
        review: &AdPostReview,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO export_ad_review (project_id, network, disclosure, acknowledged)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (project_id, network) DO UPDATE SET
                     disclosure = excluded.disclosure,
                     acknowledged = excluded.acknowledged",
                params![
                    project.to_string(),
                    network.code(),
                    review.disclosure.code(),
                    review.acknowledged.join("\n"),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        Channel, ChannelDetails, ChannelDraft, ChannelRepository, Generation, GenerationId, Niche,
        ProfileRepository, Provider, TemplateBody, TemplateKind, TemplateRepository, TemplateUsed,
        TemplateVersion, Theme, ThemeIdea, ThemeRepository, TokenUsage, UiLanguage, UserProfile,
        VideoProject,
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

    /// A metadata generation, through a saved metadata template.
    fn generation(db: &Database, project: &VideoProject) -> Generation {
        let body = TemplateBody::new(TemplateKind::Metadata, "", "Posts for {{networks}}").unwrap();
        let version = TemplateVersion::first(project.owner, body, time(1));
        db.add_template_version(&version).unwrap();
        Generation {
            id: GenerationId::new(),
            owner: project.owner,
            project: project.id,
            provider: Provider::Claude,
            model: "claude-opus-5-5".into(),
            template: TemplateUsed {
                id: version.id,
                number: version.number,
            },
            instructions: String::new(),
            prompt: "Posts for youtube, tiktok".into(),
            output: "{\"posts\":[]}".into(),
            usage: TokenUsage {
                input_tokens: 900,
                output_tokens: 300,
                cached_input_tokens: 0,
            },
            generated_at: time(5_000),
            job: None,
        }
    }

    fn draft(title: &str, description: &str, tags: &[&str]) -> VideoMetadataDraft {
        VideoMetadataDraft {
            title: title.into(),
            description: description.into(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        }
    }

    #[test]
    fn metadata_round_trips_per_network_and_saving_again_replaces_it() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        assert_eq!(db.video_metadata(project.id).unwrap(), []);
        let generated = generation(&db, &project);
        let tiktok = VideoMetadata::generated(
            Network::TikTok,
            draft("", "The probe nobody found.", &["space", "nasa"]),
            generated.clone(),
            time(6_000),
        );
        let mut youtube = VideoMetadata::generated(
            Network::YouTube,
            draft("The lost probe", "What happened.", &["space history"]),
            generated,
            time(6_000),
        );
        db.save_video_metadata(&[tiktok.clone(), youtube.clone()])
            .unwrap();
        assert_eq!(
            db.video_metadata(project.id).unwrap(),
            [youtube.clone(), tiktok.clone()]
        );

        youtube.edit(draft("The probe", "Edited.", &[]), time(7_000));
        db.save_video_metadata(std::slice::from_ref(&youtube))
            .unwrap();
        assert_eq!(db.video_metadata(project.id).unwrap(), [youtube, tiktok]);
    }

    #[test]
    fn the_titles_to_pick_from_are_kept_and_the_favorite_never_covers_the_users_own() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let titles = ["The lost probe", "Where did it go?", "It left in 1977"];
        let mut written = VideoMetadata::generated(
            Network::YouTube,
            draft(titles[0], "What happened.", &[]),
            generation(&db, &project),
            time(6_000),
        )
        .offering(titles.map(str::to_owned).to_vec());
        db.save_video_metadata(std::slice::from_ref(&written))
            .unwrap();
        let stored = || db.video_metadata(project.id).unwrap().remove(0);
        assert_eq!(stored(), written);

        assert!(db.favor_title(&written, titles[1]).unwrap());
        assert_eq!(stored().title(), titles[1]);
        assert_eq!(stored().titles(), titles);
        assert!(!stored().is_edited(), "the user changed nothing");

        // Another call's answer, then the user's own words.
        let other = VideoMetadata::generated(
            Network::YouTube,
            draft("Another", "", &[]),
            Generation {
                id: GenerationId::new(),
                ..written.generation().clone()
            },
            time(6_500),
        );
        assert!(!db.favor_title(&other, "Another").unwrap());
        written.edit(draft("Mine", "Edited.", &[]), time(7_000));
        db.save_video_metadata(std::slice::from_ref(&written))
            .unwrap();
        assert!(!db.favor_title(&written, titles[2]).unwrap());
        assert_eq!(stored().title(), "Mine");
        assert_eq!(stored().titles(), titles);
    }

    #[test]
    fn an_export_round_trips_and_a_new_one_replaces_it() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut export = Export {
            project: project.id,
            owner: project.owner,
            network: Network::Kick,
            account: NetworkAccountId::new(),
            package: "The lost probe (1a2b3c4d)".into(),
            video_file: "The lost probe.mp4".into(),
            render: RenderId::new(),
            post: "0123456789abcdef".into(),
            exported_at: time(8_000),
        };
        db.save_export(&export).unwrap();
        assert_eq!(db.exports(project.id).unwrap(), [export.clone()]);
        export.video_file = "Renamed.mp4".into();
        export.render = RenderId::new();
        export.exported_at = time(9_000);
        db.save_export(&export).unwrap();
        assert_eq!(db.exports(project.id).unwrap(), [export]);
        assert_eq!(db.exports(VideoProjectId::new()).unwrap(), []);
    }

    #[test]
    fn an_exports_ad_review_round_trips_per_network_and_is_replaced() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        assert_eq!(
            db.export_ad_review(project.id, Network::Kick).unwrap(),
            None
        );
        let review = bardo_domain::AdPostReview {
            disclosure: bardo_domain::CommercialDisclosure::YourBrand,
            sponsors: Vec::new(),
            acknowledged: vec!["category:health".into()],
        };
        db.save_export_ad_review(project.id, Network::Kick, &review)
            .unwrap();
        assert_eq!(
            db.export_ad_review(project.id, Network::Kick).unwrap(),
            Some(review)
        );
        assert_eq!(db.export_ad_review(project.id, Network::X).unwrap(), None);
        let again = bardo_domain::AdPostReview {
            disclosure: bardo_domain::CommercialDisclosure::None,
            ..Default::default()
        };
        db.save_export_ad_review(project.id, Network::Kick, &again)
            .unwrap();
        assert_eq!(
            db.export_ad_review(project.id, Network::Kick).unwrap(),
            Some(again)
        );
    }
}
