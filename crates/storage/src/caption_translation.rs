//! What was translated of a highlight's captions (#718): every translation
//! a video had made, in order, by language.

use bardo_domain::{
    CaptionTranslationRepository, ContentLanguage, RepositoryError, TranslatedText, Translations,
    VideoProjectId,
};
use rusqlite::params;

use crate::{Database, boxed};

impl CaptionTranslationRepository for Database {
    fn caption_translations(
        &self,
        project: VideoProjectId,
        language: ContentLanguage,
    ) -> Result<Translations, RepositoryError> {
        self.conn()
            .prepare_cached(
                "SELECT source, text FROM caption_translation
                 WHERE project_id = ?1 AND language = ?2 ORDER BY position",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(params![project.to_string(), language.code()], |row| {
                        Ok(TranslatedText {
                            source: row.get(0)?,
                            text: row.get(1)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map(Translations)
            .map_err(boxed)
    }

    fn add_caption_translations(
        &self,
        project: VideoProjectId,
        language: ContentLanguage,
        made: &[TranslatedText],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for text in made {
            // The video's row decides: one deleted meanwhile takes nothing.
            tx.execute(
                "INSERT INTO caption_translation (project_id, language, position, source, text)
                 SELECT id, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM caption_translation
                                 WHERE project_id = ?1 AND language = ?2), ?3, ?4
                 FROM video_project WHERE id = ?1",
                params![project.to_string(), language.code(), text.source, text.text],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight_video::tests::made;

    #[test]
    fn translations_are_kept_in_order_by_language_and_go_with_the_video() {
        let made = made();
        let db = &made.store.db;
        let project = made.video.project;
        let text = |source: &str, text: &str| TranslatedText {
            source: source.into(),
            text: text.into(),
        };
        let (pt, de) = (ContentLanguage::Portuguese, ContentLanguage::German);
        let first = [text("One.", "Um."), text("Two.", "Dois.")];
        db.add_caption_translations(project, pt, &first).unwrap();
        db.add_caption_translations(project, de, &[text("One.", "Eins.")])
            .unwrap();
        db.add_caption_translations(project, pt, &[text("One.", "Uma.")])
            .unwrap();
        let kept = db.caption_translations(project, pt).unwrap();
        assert_eq!(kept.0.len(), 3);
        assert_eq!(kept.of("One."), Some("Uma."));
        assert_eq!(
            db.caption_translations(project, de).unwrap().of("One."),
            Some("Eins.")
        );
        // A video that is not there takes nothing.
        let gone = VideoProjectId::new();
        db.add_caption_translations(gone, pt, &first).unwrap();
        assert_eq!(
            db.caption_translations(gone, pt).unwrap(),
            Translations::default()
        );
    }
}
