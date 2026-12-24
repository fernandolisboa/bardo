//! What highlights take from the user beside their options (#713): the
//! lists of words they cover or leave out, and each channel's mark.

use bardo_domain::{
    ChannelId, ChannelMarkRepository, ProfileId, RepositoryError, WordList, WordListRepository,
};
use rusqlite::{OptionalExtension, params};

use crate::{Database, boxed};

impl WordListRepository for Database {
    fn word_list(
        &self,
        owner: ProfileId,
        list: WordList,
    ) -> Result<Option<Vec<String>>, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT words FROM word_list WHERE profile_id = ?1 AND list = ?2",
                params![owner.to_string(), list.code()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(boxed)?
            .map(|words| serde_json::from_str(&words).map_err(boxed))
            .transpose()
    }

    fn save_word_list(
        &self,
        owner: ProfileId,
        list: WordList,
        words: Option<&[String]>,
    ) -> Result<(), RepositoryError> {
        let conn = self.conn();
        match words {
            Some(words) => conn.execute(
                "INSERT INTO word_list (profile_id, list, words) VALUES (?1, ?2, ?3)
                 ON CONFLICT (profile_id, list) DO UPDATE SET words = excluded.words",
                params![
                    owner.to_string(),
                    list.code(),
                    serde_json::to_string(words).map_err(boxed)?
                ],
            ),
            None => conn.execute(
                "DELETE FROM word_list WHERE profile_id = ?1 AND list = ?2",
                params![owner.to_string(), list.code()],
            ),
        }
        .map(drop)
        .map_err(boxed)
    }
}

impl ChannelMarkRepository for Database {
    fn channel_mark(&self, channel: ChannelId) -> Result<Option<Vec<u8>>, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT picture FROM channel_mark WHERE channel_id = ?1",
                [channel.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)
    }

    fn save_channel_mark(
        &self,
        channel: ChannelId,
        picture: Option<&[u8]>,
    ) -> Result<(), RepositoryError> {
        let conn = self.conn();
        match picture {
            Some(picture) => conn.execute(
                "INSERT INTO channel_mark (channel_id, picture) VALUES (?1, ?2)
                 ON CONFLICT (channel_id) DO UPDATE SET picture = excluded.picture",
                params![channel.to_string(), picture],
            ),
            None => conn.execute(
                "DELETE FROM channel_mark WHERE channel_id = ?1",
                [channel.to_string()],
            ),
        }
        .map(drop)
        .map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        ContentLanguage, HighlightPiece, HighlightPieceId, HighlightPieceRepository,
        HighlightRepository, SourceRange,
    };

    use super::*;
    use crate::highlight_video::tests::made;

    #[test]
    fn a_list_is_as_it_came_until_it_is_changed_and_again_once_put_back() {
        let made = made();
        let (db, owner) = (&made.store.db, made.store.owner);
        let masked = WordList::Masked;
        assert_eq!(db.word_list(owner, masked).unwrap(), None);
        let words = ["damn".to_owned(), "porra".to_owned()];
        db.save_word_list(owner, masked, Some(&words)).unwrap();
        // An empty list is one the user emptied.
        let fillers = WordList::Fillers(ContentLanguage::Portuguese);
        db.save_word_list(owner, fillers, Some(&[])).unwrap();
        assert_eq!(db.word_list(owner, masked).unwrap().unwrap(), words);
        assert_eq!(db.word_list(owner, fillers).unwrap(), Some(Vec::new()));
        db.save_word_list(owner, fillers, None).unwrap();
        assert_eq!(db.word_list(owner, fillers).unwrap(), None);
    }

    /// The migration's last statements over a piece cut before it.
    #[test]
    fn a_piece_cut_before_finds_the_strongest_sentence_of_its_highlight() {
        let made = made();
        let db = &made.store.db;
        let from = Duration::from_millis(50_250);
        let piece = HighlightPiece {
            id: HighlightPieceId::new(),
            project: made.video.project,
            owner: made.store.owner,
            picture: "piece-1.mp4".into(),
            voice: "piece-1.flac".into(),
            from,
            length: Duration::from_secs(60),
            stretch: SourceRange {
                start: made.video.stretch.start - from,
                end: made.video.stretch.end - from,
            },
            words: Vec::new(),
            strongest: None,
            strong: Vec::new(),
            sounds: Vec::new(),
            made_at: SystemTime::UNIX_EPOCH,
            dub: None,
        };
        db.save_highlight_piece(&piece).unwrap();
        let migration = include_str!("../migrations/0154_highlight_touches.sql");
        let start = migration.find("UPDATE highlight_piece").unwrap();
        let end = migration.find("-- The user's lists").unwrap();
        db.conn().execute_batch(&migration[start..end]).unwrap();
        let said = db
            .highlight(made.video.highlight.unwrap())
            .unwrap()
            .unwrap()
            .strongest
            .unwrap();
        let found = db.highlight_piece(made.video.project).unwrap().unwrap();
        let strongest = found.strongest.unwrap();
        assert_eq!(strongest.start, said.start - piece.from);
        assert_eq!(strongest.end, said.end - piece.from);
    }
}
