//! Source videos (#705): the `source_video` table. The files are the
//! user's: nothing here opens, moves or removes one.

use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    ChannelId, CreditField, CreditFound, CreditOrigin, ProfileId, ProjectId, RepositoryError,
    SourceCredit, SourceFacts, SourceFile, SourceLink, SourceRange, SourceVideo, SourceVideoId,
    SourceVideoRepository, moved_to_file,
};
use rusqlite::{Connection, OptionalExtension, Row, named_params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT_SOURCE: &str = "SELECT id, profile_id, owner_project_id, channel_id, path, \
     file_name, size_bytes, fingerprint, length_ms, width, height, rate_num, rate_den, \
     video_codec, audio_codec, sample_rate, audio_channels, tag_author, tag_title, tag_address, \
     range_start_ms, range_end_ms, link, author, author_origin, title, title_origin, address, \
     address_origin, added_at, updated_at FROM source_video";

pub(crate) fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

pub(crate) fn duration(millis: i64) -> Duration {
    Duration::from_millis(u64::try_from(millis).unwrap_or(0))
}

fn id<T: From<Uuid>>(text: &str) -> Result<T, RepositoryError> {
    Uuid::parse_str(text).map(T::from).map_err(boxed)
}

/// A row as stored, its identifiers still text.
struct SourceRow {
    id: String,
    owner: String,
    project: Option<String>,
    channel: Option<String>,
    source: SourceVideo,
}

impl SourceRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let mut credit = SourceCredit::default();
        for (field, text, origin) in [
            (CreditField::Author, "author", "author_origin"),
            (CreditField::Title, "title", "title_origin"),
            (CreditField::Address, "address", "address_origin"),
        ] {
            if let Some(text) = row.get::<_, Option<String>>(text)? {
                // An origin a newer Bardo wrote reads as typed: it is
                // never overwritten.
                let origin = row
                    .get::<_, Option<String>>(origin)?
                    .and_then(|code| CreditOrigin::from_code(&code))
                    .unwrap_or(CreditOrigin::Typed);
                credit.restore(field, &text, origin);
            }
        }
        let range = match (
            row.get::<_, Option<i64>>("range_start_ms")?,
            row.get::<_, Option<i64>>("range_end_ms")?,
        ) {
            (Some(start), Some(end)) => Some(SourceRange {
                start: duration(start),
                end: duration(end),
            }),
            _ => None,
        };
        let source = SourceVideo {
            id: SourceVideoId::from(Uuid::nil()),
            owner: ProfileId::from(Uuid::nil()),
            owner_project: None,
            channel: None,
            file: SourceFile {
                path: row.get::<_, Option<String>>("path")?.map(PathBuf::from),
                name: row.get("file_name")?,
                size: u64::try_from(row.get::<_, i64>("size_bytes")?).unwrap_or(0),
                fingerprint: row.get("fingerprint")?,
                facts: SourceFacts {
                    length: duration(row.get("length_ms")?),
                    width: row.get("width")?,
                    height: row.get("height")?,
                    frame_rate: (row.get("rate_num")?, row.get("rate_den")?),
                    video_codec: row.get("video_codec")?,
                    audio_codec: row.get("audio_codec")?,
                    sample_rate: row.get("sample_rate")?,
                    audio_channels: row.get("audio_channels")?,
                },
                tags: CreditFound {
                    author: row.get("tag_author")?,
                    title: row.get("tag_title")?,
                    address: row.get("tag_address")?,
                },
            },
            range,
            // Read again as a pasted one is: a package's or a hand-made
            // row's link gets no more trust than the user's text.
            link: row
                .get::<_, Option<String>>("link")?
                .and_then(|link| SourceLink::parse(&link)),
            credit,
            added_at: from_unix_millis(row.get("added_at")?),
            updated_at: from_unix_millis(row.get("updated_at")?),
        };
        Ok(Self {
            id: row.get("id")?,
            owner: row.get("profile_id")?,
            project: row.get("owner_project_id")?,
            channel: row.get("channel_id")?,
            source,
        })
    }

    fn into_source(self) -> Result<SourceVideo, RepositoryError> {
        Ok(SourceVideo {
            id: id(&self.id)?,
            owner: id(&self.owner)?,
            owner_project: self.project.as_deref().map(id::<ProjectId>).transpose()?,
            channel: self.channel.as_deref().map(id::<ChannelId>).transpose()?,
            ..self.source
        })
    }
}

/// Inserts `source`, or writes it whole.
fn save(conn: &Connection, source: &SourceVideo) -> rusqlite::Result<()> {
    let file = &source.file;
    let facts = &file.facts;
    let credit = |field| source.credit.stored(field).map(|held| held.text.as_str());
    let origin = |field| source.credit.stored(field).map(|held| held.origin.code());
    conn.execute(
        "INSERT INTO source_video (id, profile_id, owner_project_id, channel_id, path,
                 file_name, size_bytes, fingerprint, length_ms, width, height, rate_num,
                 rate_den, video_codec, audio_codec, sample_rate, audio_channels, tag_author,
                 tag_title, tag_address, range_start_ms, range_end_ms, link, author,
                 author_origin, title, title_origin, address, address_origin, added_at,
                 updated_at)
             VALUES (:id, :owner, :project, :channel, :path, :name, :size, :fingerprint,
                 :length, :width, :height, :rate_num, :rate_den, :video_codec, :audio_codec,
                 :sample_rate, :audio_channels, :tag_author, :tag_title, :tag_address,
                 :range_start, :range_end, :link, :author, :author_origin, :title,
                 :title_origin, :address, :address_origin, :added_at, :updated_at)
             ON CONFLICT (id) DO UPDATE SET
                 channel_id = excluded.channel_id,
                 path = excluded.path,
                 file_name = excluded.file_name,
                 size_bytes = excluded.size_bytes,
                 fingerprint = excluded.fingerprint,
                 length_ms = excluded.length_ms,
                 width = excluded.width,
                 height = excluded.height,
                 rate_num = excluded.rate_num,
                 rate_den = excluded.rate_den,
                 video_codec = excluded.video_codec,
                 audio_codec = excluded.audio_codec,
                 sample_rate = excluded.sample_rate,
                 audio_channels = excluded.audio_channels,
                 tag_author = excluded.tag_author,
                 tag_title = excluded.tag_title,
                 tag_address = excluded.tag_address,
                 range_start_ms = excluded.range_start_ms,
                 range_end_ms = excluded.range_end_ms,
                 link = excluded.link,
                 author = excluded.author,
                 author_origin = excluded.author_origin,
                 title = excluded.title,
                 title_origin = excluded.title_origin,
                 address = excluded.address,
                 address_origin = excluded.address_origin,
                 updated_at = excluded.updated_at",
        named_params! {
            ":id": source.id.to_string(),
            ":owner": source.owner.to_string(),
            ":project": source.owner_project.map(|id| id.to_string()),
            ":channel": source.channel.map(|id| id.to_string()),
            ":path": file.path.as_ref().map(|path| path.to_string_lossy()),
            ":name": file.name,
            ":size": i64::try_from(file.size).unwrap_or(i64::MAX),
            ":fingerprint": file.fingerprint,
            ":length": millis(facts.length),
            ":width": facts.width,
            ":height": facts.height,
            ":rate_num": facts.frame_rate.0,
            ":rate_den": facts.frame_rate.1,
            ":video_codec": facts.video_codec,
            ":audio_codec": facts.audio_codec,
            ":sample_rate": facts.sample_rate,
            ":audio_channels": facts.audio_channels,
            ":tag_author": file.tags.author,
            ":tag_title": file.tags.title,
            ":tag_address": file.tags.address,
            ":range_start": source.range.map(|range| millis(range.start)),
            ":range_end": source.range.map(|range| millis(range.end)),
            ":link": source.link.as_ref().map(|link| link.address()),
            ":author": credit(CreditField::Author),
            ":author_origin": origin(CreditField::Author),
            ":title": credit(CreditField::Title),
            ":title_origin": origin(CreditField::Title),
            ":address": credit(CreditField::Address),
            ":address_origin": origin(CreditField::Address),
            ":added_at": to_unix_millis(source.added_at),
            ":updated_at": to_unix_millis(source.updated_at),
        },
    )?;
    Ok(())
}

impl SourceVideoRepository for Database {
    fn save_source_video(&self, source: &SourceVideo) -> Result<(), RepositoryError> {
        save(&self.conn(), source).map_err(boxed)
    }

    fn source_video(&self, id: SourceVideoId) -> Result<Option<SourceVideo>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!("{SELECT_SOURCE} WHERE id = ?1"))
            .map_err(boxed)?;
        let mut rows = statement
            .query_map([id.to_string()], SourceRow::read)
            .map_err(boxed)?;
        rows.next()
            .transpose()
            .map_err(boxed)?
            .map(SourceRow::into_source)
            .transpose()
    }

    fn source_videos(
        &self,
        owner: ProfileId,
        project: Option<ProjectId>,
    ) -> Result<Vec<SourceVideo>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!(
                "{SELECT_SOURCE} WHERE profile_id = ?1 AND owner_project_id IS ?2
                 ORDER BY added_at DESC, id"
            ))
            .map_err(boxed)?;
        let rows = statement
            .query_map(
                (owner.to_string(), project.map(|id| id.to_string())),
                SourceRow::read,
            )
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        rows.into_iter().map(SourceRow::into_source).collect()
    }

    fn fill_said_credit(
        &self,
        id: SourceVideoId,
        fingerprint: &str,
        found: &CreditFound,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        // The credit read and written with nothing between: the user may
        // be saving the form.
        let transaction = conn.transaction().map_err(boxed)?;
        let held = transaction
            .query_row(
                &format!("{SELECT_SOURCE} WHERE id = ?1 AND fingerprint = ?2"),
                [&id.to_string(), fingerprint],
                SourceRow::read,
            )
            .optional()
            .map_err(boxed)?;
        let Some(held) = held else {
            return Ok(());
        };
        let mut credit = held.source.credit.clone();
        credit.fill(CreditOrigin::Said, found);
        if credit == held.source.credit {
            return Ok(());
        }
        let text = |field| credit.stored(field).map(|held| held.text.as_str());
        let origin = |field| credit.stored(field).map(|held| held.origin.code());
        transaction
            .execute(
                "UPDATE source_video SET author = :author, author_origin = :author_origin,
                     title = :title, title_origin = :title_origin, address = :address,
                     address_origin = :address_origin WHERE id = :id",
                named_params! {
                    ":id": id.to_string(),
                    ":author": text(CreditField::Author),
                    ":author_origin": origin(CreditField::Author),
                    ":title": text(CreditField::Title),
                    ":title_origin": origin(CreditField::Title),
                    ":address": text(CreditField::Address),
                    ":address_origin": origin(CreditField::Address),
                },
            )
            .map_err(boxed)?;
        transaction.commit().map_err(boxed)
    }

    fn give_awaited_file(
        &self,
        source: &SourceVideo,
        awaited: &str,
        later: i64,
    ) -> Result<Option<usize>, RepositoryError> {
        let id = source.id.to_string();
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(boxed)?;
        let waits: bool = transaction
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM source_video WHERE id = ?1 AND fingerprint = ?2)",
                [&id, awaited],
                |row| row.get(0),
            )
            .map_err(boxed)?;
        if !waits {
            return Ok(None);
        }
        save(&transaction, source).map_err(boxed)?;
        let highlights: Vec<(String, i64, i64)> = transaction
            .prepare("SELECT id, start_ms, end_ms FROM highlight WHERE source_id = ?1")
            .and_then(|mut statement| {
                statement
                    .query_map([&id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                    .collect()
            })
            .map_err(boxed)?;
        let mut left_out = 0;
        for (highlight, start, end) in highlights {
            let stretch = SourceRange {
                start: duration(start),
                end: duration(end),
            };
            match moved_to_file(stretch, later, source.file.facts.length) {
                Some(moved) => transaction.execute(
                    "UPDATE highlight SET start_ms = ?2, end_ms = ?3 WHERE id = ?1",
                    (&highlight, millis(moved.start), millis(moved.end)),
                ),
                None => {
                    left_out += 1;
                    transaction.execute("DELETE FROM highlight WHERE id = ?1", [&highlight])
                }
            }
            .map_err(boxed)?;
        }
        transaction.commit().map_err(boxed)?;
        Ok(Some(left_out))
    }

    fn delete_source_video(&self, id: SourceVideoId) -> Result<(), RepositoryError> {
        self.conn()
            .execute("DELETE FROM source_video WHERE id = ?1", [id.to_string()])
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        ProfileRepository, Project, ProjectColor, ProjectDetails, ProjectDraft, ProjectRepository,
        UiLanguage, UserProfile,
    };

    use super::*;

    pub(crate) struct Store {
        pub(crate) db: Database,
        pub(crate) owner: ProfileId,
        pub(crate) project: ProjectId,
    }

    pub(crate) fn store() -> Store {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        let project = Project::new(
            profile.id,
            ProjectDetails::validate(ProjectDraft {
                name: "Space".into(),
                color: ProjectColor::Amber,
            })
            .unwrap(),
            SystemTime::UNIX_EPOCH,
        );
        db.save_project(&project).unwrap();
        Store {
            db,
            owner: profile.id,
            project: project.id,
        }
    }

    pub(crate) fn source(store: &Store, project: Option<ProjectId>, added: u64) -> SourceVideo {
        let link = SourceLink::parse("https://vimeo.com/76979871").unwrap();
        let mut credit = SourceCredit::default();
        credit.follow_link(Some(&link), &CreditFound::default());
        credit.type_in(CreditField::Author, "Someone");
        SourceVideo {
            id: SourceVideoId::new(),
            owner: store.owner,
            owner_project: project,
            channel: None,
            file: SourceFile {
                path: Some(PathBuf::from("/videos/talk.mp4")),
                name: "talk.mp4".into(),
                size: 21_474_836_480,
                fingerprint: "abc".into(),
                facts: SourceFacts {
                    length: Duration::from_millis(5_400_250),
                    width: 1920,
                    height: 1080,
                    frame_rate: (30_000, 1001),
                    video_codec: "h264".into(),
                    audio_codec: "aac".into(),
                    sample_rate: 48_000,
                    audio_channels: 2,
                },
                tags: CreditFound {
                    title: Some("Tagged".into()),
                    ..CreditFound::default()
                },
            },
            range: Some(SourceRange {
                start: Duration::from_secs(60),
                end: Duration::from_secs(3600),
            }),
            link: Some(link),
            credit,
            added_at: SystemTime::UNIX_EPOCH + Duration::from_secs(added),
            updated_at: SystemTime::UNIX_EPOCH + Duration::from_secs(added),
        }
    }

    #[test]
    fn a_source_reads_back_as_it_was_saved() {
        let store = store();
        let mut held = source(&store, Some(store.project), 5);
        store.db.save_source_video(&held).unwrap();
        assert_eq!(
            store.db.source_video(held.id).unwrap().as_ref(),
            Some(&held)
        );
        // Saved again, everything but whose it is and when it came.
        held.file.path = None;
        held.file.tags = CreditFound::default();
        held.range = None;
        held.link = None;
        held.credit = SourceCredit::default();
        held.updated_at += Duration::from_secs(1);
        store.db.save_source_video(&held).unwrap();
        assert_eq!(
            store.db.source_video(held.id).unwrap().as_ref(),
            Some(&held)
        );
        store.db.delete_source_video(held.id).unwrap();
        assert_eq!(store.db.source_video(held.id).unwrap(), None);
    }

    #[test]
    fn each_place_lists_its_own_the_newest_first() {
        let store = store();
        let old = source(&store, Some(store.project), 1);
        let new = source(&store, Some(store.project), 2);
        let loose = source(&store, None, 3);
        for held in [&old, &new, &loose] {
            store.db.save_source_video(held).unwrap();
        }
        let ids = |project| -> Vec<SourceVideoId> {
            store
                .db
                .source_videos(store.owner, project)
                .unwrap()
                .iter()
                .map(|source| source.id)
                .collect()
        };
        assert_eq!(ids(Some(store.project)), [new.id, old.id]);
        assert_eq!(ids(None), [loose.id]);
    }

    #[test]
    fn an_unknown_origin_reads_as_typed_and_an_unreadable_link_as_none() {
        let store = store();
        let held = source(&store, None, 1);
        store.db.save_source_video(&held).unwrap();
        store
            .db
            .conn()
            .execute(
                "UPDATE source_video SET address_origin = 'later', link = 'file:///etc/passwd'",
                [],
            )
            .unwrap();
        let read = store.db.source_video(held.id).unwrap().unwrap();
        assert_eq!(read.link, None);
        assert_eq!(
            read.credit.get(CreditField::Address).unwrap().origin,
            CreditOrigin::Typed
        );
    }
    #[test]
    fn what_is_said_fills_an_empty_credit_and_nothing_else() {
        let store = store();
        let mut held = source(&store, None, 5);
        held.credit = SourceCredit::default();
        held.credit.type_in(CreditField::Title, "Mine");
        store.db.save_source_video(&held).unwrap();
        let said = CreditFound {
            author: Some("The Show".into()),
            title: Some("Another title".into()),
            address: None,
        };
        store.db.fill_said_credit(held.id, "other", &said).unwrap();
        assert_eq!(
            store.db.source_video(held.id).unwrap().as_ref(),
            Some(&held)
        );
        store.db.fill_said_credit(held.id, "abc", &said).unwrap();
        let mut credited = held.clone();
        credited.credit.fill(CreditOrigin::Said, &said);
        assert_eq!(credited.credit.text(CreditField::Author), "The Show");
        assert_eq!(credited.credit.text(CreditField::Title), "Mine");
        assert_eq!(store.db.source_video(held.id).unwrap(), Some(credited));
        store
            .db
            .fill_said_credit(SourceVideoId::new(), "abc", &said)
            .unwrap();
    }
}
