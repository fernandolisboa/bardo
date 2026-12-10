//! A dossier's media pool, its last search's tally and the media banks'
//! switches (#440, migration 0105).

use bardo_domain::{
    BankCode, BankFailure, CandidateId, CandidateReview, CandidateState, DossierEntryId, FoundKind,
    LeftOutCount, LicenceCode, MediaAssetId, MediaCandidate, MediaPoolRepository, ProfileId,
    RepositoryError, SearchTally, VideoProjectId, Warning,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

/// A stored value Bardo does not know.
#[derive(Debug, thiserror::Error)]
#[error("unknown stored value: {0}")]
struct Unknown(String);

fn unknown(value: &str) -> RepositoryError {
    boxed(Unknown(value.to_owned()))
}

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

fn licence(code: &str) -> Result<LicenceCode, RepositoryError> {
    code.parse().map_err(|_| unknown(code))
}

const COLUMNS: &str = "id, project_id, bank, result_id, kind, page, file, thumbnail, preview,
    title, author, author_page, width, height, seconds, licence, stated, raw_licence,
    restrictions, term, state, found_at, asset_id, reviewed_at, review_model, summary,
    look_line, fit, fit_reason, illustrates, warnings";

pub(crate) fn insert_candidate(
    conn: &Connection,
    candidate: &MediaCandidate,
) -> Result<(), RepositoryError> {
    let stated: Vec<String> = candidate.stated.iter().map(|code| code.code()).collect();
    let review = candidate.review.as_ref();
    conn.execute(
        &format!(
            "INSERT INTO media_candidate ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
             ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25,
             ?26, ?27, ?28, ?29, ?30, ?31)"
        ),
        params![
            candidate.id.to_string(),
            candidate.project.to_string(),
            candidate.bank.code(),
            candidate.result_id,
            candidate.kind.code(),
            candidate.page,
            candidate.file,
            candidate.thumbnail,
            candidate.preview,
            candidate.title,
            candidate.author,
            candidate.author_page,
            candidate.width,
            candidate.height,
            candidate.seconds,
            candidate.licence.code(),
            stated.join(","),
            candidate.raw_licence,
            candidate.restrictions.join("\n"),
            candidate.term,
            candidate.state.code(),
            to_unix_millis(candidate.found_at),
            candidate.asset.map(|asset| asset.to_string()),
            review.map(|review| to_unix_millis(review.reviewed_at)),
            review.map(|review| review.model.as_str()),
            review.map(|review| review.summary.as_str()),
            review.map(|review| review.look.as_str()),
            review.map(|review| review.fit),
            review.map(|review| review.reason.as_str()),
            review.map(|review| entries_text(&review.illustrates)),
            review.map(|review| warnings_text(&review.warnings)),
        ],
    )
    .map_err(boxed)?;
    Ok(())
}

fn entries_text(entries: &[DossierEntryId]) -> String {
    entries
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn warnings_text(warnings: &[Warning]) -> String {
    warnings
        .iter()
        .map(|warning| warning.code())
        .collect::<Vec<_>>()
        .join(",")
}

/// The review kept in a row's review columns (from `at`), if any, with its
/// texts cleaned as the review keeps them (a package may carry any row).
/// An entry id this build cannot read is left out; warnings it cannot read,
/// or none stored, count as every warning the review gives, so a rule that
/// permits something on a review's word holds back.
fn review_at(row: &Row<'_>, at: usize) -> Result<Option<CandidateReview>, RepositoryError> {
    let Some(reviewed_at) = row.get::<_, Option<i64>>(at).map_err(boxed)? else {
        return Ok(None);
    };
    let text = |index: usize| -> Result<String, RepositoryError> {
        Ok(row
            .get::<_, Option<String>>(at + index)
            .map_err(boxed)?
            .unwrap_or_default())
    };
    let fit: Option<i64> = row.get(at + 4).map_err(boxed)?;
    Ok(Some(
        CandidateReview {
            model: text(1)?,
            summary: text(2)?,
            look: text(3)?,
            fit: u8::try_from(fit.unwrap_or(0).clamp(0, 100)).unwrap_or(0),
            reason: text(5)?,
            illustrates: text(6)?
                .split(',')
                .filter_map(|id| Uuid::parse_str(id).ok().map(DossierEntryId::from))
                .collect(),
            warnings: warnings_of(row.get::<_, Option<String>>(at + 7).map_err(boxed)?),
            reviewed_at: from_unix_millis(reviewed_at),
        }
        .kept(),
    ))
}

/// The warnings a stored review holds; every one the review gives when the
/// column is empty of meaning (NULL) or holds a code this build cannot
/// read.
fn warnings_of(stored: Option<String>) -> Vec<Warning> {
    let Some(stored) = stored else {
        return Warning::OF_THE_REVIEW.to_vec();
    };
    let mut warnings = Vec::new();
    for code in stored.split(',').filter(|code| !code.is_empty()) {
        match Warning::from_code(code) {
            Some(warning) if Warning::OF_THE_REVIEW.contains(&warning) => warnings.push(warning),
            _ => return Warning::OF_THE_REVIEW.to_vec(),
        }
    }
    warnings
}

fn candidate(row: &Row<'_>) -> Result<MediaCandidate, RepositoryError> {
    let text = |index: usize| -> Result<String, RepositoryError> {
        row.get::<_, String>(index).map_err(boxed)
    };
    let maybe = |index: usize| -> Result<Option<String>, RepositoryError> {
        row.get::<_, Option<String>>(index).map_err(boxed)
    };
    let bank = text(2)?;
    let kind = text(4)?;
    let state = text(20)?;
    let stated = text(16)?;
    let restrictions: Vec<String> = text(18)?
        .split('\n')
        .filter(|restriction| !restriction.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(MediaCandidate {
        id: CandidateId::from(uuid(&text(0)?)?),
        project: VideoProjectId::from(uuid(&text(1)?)?),
        bank: bank.parse().map_err(|_| unknown(&bank))?,
        result_id: text(3)?,
        kind: FoundKind::from_code(&kind).ok_or_else(|| unknown(&kind))?,
        page: text(5)?,
        file: text(6)?,
        thumbnail: text(7)?,
        preview: maybe(8)?,
        title: text(9)?,
        author: text(10)?,
        author_page: maybe(11)?,
        width: row.get(12).map_err(boxed)?,
        height: row.get(13).map_err(boxed)?,
        seconds: row.get(14).map_err(boxed)?,
        licence: licence(&text(15)?)?,
        stated: stated
            .split(',')
            .filter(|code| !code.is_empty())
            .map(licence)
            .collect::<Result<_, _>>()?,
        raw_licence: text(17)?,
        restrictions,
        term: text(19)?,
        state: CandidateState::from_code(&state).ok_or_else(|| unknown(&state))?,
        found_at: from_unix_millis(row.get(21).map_err(boxed)?),
        asset: maybe(22)?
            .map(|asset| uuid(&asset).map(MediaAssetId::from))
            .transpose()?,
        review: review_at(row, 23)?,
    })
}

pub(crate) fn candidates_of(
    conn: &Connection,
    project: VideoProjectId,
) -> Result<Vec<MediaCandidate>, RepositoryError> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM media_candidate WHERE project_id = ?1
             ORDER BY found_at, rowid"
        ))
        .map_err(boxed)?;
    let mut rows = statement
        .query(params![project.to_string()])
        .map_err(boxed)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().map_err(boxed)? {
        found.push(candidate(row)?);
    }
    Ok(found)
}

impl MediaPoolRepository for Database {
    fn candidates(&self, project: VideoProjectId) -> Result<Vec<MediaCandidate>, RepositoryError> {
        candidates_of(&self.conn(), project)
    }

    fn add_candidates(&self, candidates: &[MediaCandidate]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for candidate in candidates {
            insert_candidate(&tx, candidate)?;
        }
        tx.commit().map_err(boxed)
    }

    fn update_candidate(&self, candidate: &MediaCandidate) -> Result<(), RepositoryError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE media_candidate SET state = ?3, asset_id = ?4
                 WHERE id = ?1 AND project_id = ?2",
                params![
                    candidate.id.to_string(),
                    candidate.project.to_string(),
                    candidate.state.code(),
                    candidate.asset.map(|asset| asset.to_string()),
                ],
            )
            .map_err(boxed)?;
        if changed == 0 {
            return Err(unknown("candidate"));
        }
        Ok(())
    }

    fn save_review(
        &self,
        project: VideoProjectId,
        candidate: CandidateId,
        review: &CandidateReview,
    ) -> Result<bool, RepositoryError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE media_candidate SET reviewed_at = ?3, review_model = ?4, summary = ?5,
                     look_line = ?6, fit = ?7, fit_reason = ?8, illustrates = ?9, warnings = ?10
                 WHERE id = ?1 AND project_id = ?2 AND reviewed_at IS NULL",
                params![
                    candidate.to_string(),
                    project.to_string(),
                    to_unix_millis(review.reviewed_at),
                    review.model,
                    review.summary,
                    review.look,
                    review.fit,
                    review.reason,
                    entries_text(&review.illustrates),
                    warnings_text(&review.warnings),
                ],
            )
            .map_err(boxed)?;
        Ok(changed > 0)
    }

    fn set_look_line(
        &self,
        project: VideoProjectId,
        candidate: CandidateId,
        look: &str,
    ) -> Result<(), RepositoryError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE media_candidate SET look_line = ?3
                 WHERE id = ?1 AND project_id = ?2 AND reviewed_at IS NOT NULL",
                params![candidate.to_string(), project.to_string(), look],
            )
            .map_err(boxed)?;
        if changed == 0 {
            return Err(unknown("reviewed candidate"));
        }
        Ok(())
    }

    fn search_tally(&self, project: VideoProjectId) -> Result<SearchTally, RepositoryError> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT added, left_licence, left_networks, left_hosts, left_known, failed,
                        finished_at
                 FROM media_search_tally WHERE project_id = ?1",
                params![project.to_string()],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((added, licence, networks, hosts, known, failed, finished_at)) = row else {
            return Ok(SearchTally::default());
        };
        let count = |value: i64| usize::try_from(value).unwrap_or(0);
        let failed = failed
            .split(',')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (bank, why) = pair.split_once(':').ok_or_else(|| unknown(pair))?;
                Ok((
                    bank.parse::<BankCode>().map_err(|_| unknown(bank))?,
                    BankFailure::from_code(why).ok_or_else(|| unknown(why))?,
                ))
            })
            .collect::<Result<_, RepositoryError>>()?;
        Ok(SearchTally {
            added: count(added),
            left_out: LeftOutCount {
                licence: count(licence),
                networks: count(networks),
                hosts: count(hosts),
                known: count(known),
            },
            failed,
            finished_at: Some(from_unix_millis(finished_at)),
        })
    }

    fn save_search_tally(
        &self,
        project: VideoProjectId,
        tally: &SearchTally,
    ) -> Result<(), RepositoryError> {
        let failed: Vec<String> = tally
            .failed
            .iter()
            .map(|(bank, why)| format!("{}:{}", bank.code(), why.code()))
            .collect();
        let count = |value: usize| i64::try_from(value).unwrap_or(i64::MAX);
        self.conn()
            .execute(
                "INSERT INTO media_search_tally (project_id, added, left_licence, left_networks,
                     left_hosts, left_known, failed, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (project_id) DO UPDATE SET added = ?2, left_licence = ?3,
                     left_networks = ?4, left_hosts = ?5, left_known = ?6, failed = ?7,
                     finished_at = ?8",
                params![
                    project.to_string(),
                    count(tally.added),
                    count(tally.left_out.licence),
                    count(tally.left_out.networks),
                    count(tally.left_out.hosts),
                    count(tally.left_out.known),
                    failed.join(","),
                    to_unix_millis(tally.finished_at.unwrap_or_else(std::time::SystemTime::now)),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn bank_switches(&self, owner: ProfileId) -> Result<Vec<(BankCode, bool)>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare("SELECT bank, enabled FROM media_bank_switch WHERE profile_id = ?1")
            .map_err(boxed)?;
        let rows = statement
            .query_map(params![owner.to_string()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? == 1))
            })
            .map_err(boxed)?;
        let mut switches = Vec::new();
        for row in rows {
            let (bank, on) = row.map_err(boxed)?;
            // A bank this build does not know is left alone.
            if let Ok(bank) = bank.parse::<BankCode>() {
                switches.push((bank, on));
            }
        }
        switches.sort();
        Ok(switches)
    }

    fn set_bank_switch(
        &self,
        owner: ProfileId,
        bank: BankCode,
        on: bool,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO media_bank_switch (profile_id, bank, enabled) VALUES (?1, ?2, ?3)
                 ON CONFLICT (profile_id, bank) DO UPDATE SET enabled = ?3",
                params![owner.to_string(), bank.code(), i64::from(on)],
            )
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        AssetSource, CcVersion, LicenceRecord, LicenceRecordId, MediaAsset, MediaKind,
        MediaRightsRepository, PictureSize,
    };

    use super::*;
    use crate::media::tests::project;

    fn time(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    pub(crate) fn candidate(project: VideoProjectId, n: u32) -> MediaCandidate {
        MediaCandidate {
            id: CandidateId::new(),
            project,
            bank: BankCode::Commons,
            result_id: n.to_string(),
            kind: FoundKind::Picture,
            page: format!("https://commons.wikimedia.org/wiki/File:{n}.jpg"),
            file: format!("https://upload.wikimedia.org/{n}.jpg"),
            thumbnail: format!("https://thumb.wikimedia.org/{n}/500px-{n}.jpg"),
            preview: None,
            title: format!("Picture {n}"),
            author: "Someone".into(),
            author_page: Some("https://commons.wikimedia.org/wiki/User:Someone".into()),
            width: Some(4000),
            height: Some(3000),
            seconds: None,
            licence: LicenceCode::CcBy(CcVersion::V4_0),
            stated: vec![
                LicenceCode::CcBy(CcVersion::V4_0),
                LicenceCode::CcBySa(CcVersion::V4_0),
            ],
            raw_licence: r#"{"License":"cc-by-4.0"}"#.into(),
            restrictions: vec!["personality".into()],
            term: "moon".into(),
            state: CandidateState::Waiting,
            found_at: time(1_000 + u64::from(n)),
            asset: None,
            review: None,
        }
    }

    #[test]
    fn a_review_is_kept_once_and_its_look_line_edited() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let first = candidate(project.id, 1);
        db.add_candidates(std::slice::from_ref(&first)).unwrap();
        let entry = DossierEntryId::new();
        let review = CandidateReview {
            summary: "Um foguete na plataforma".into(),
            look: "1960s colour photo, grainy".into(),
            fit: 84,
            reason: "Shows the launch".into(),
            illustrates: vec![entry],
            warnings: vec![Warning::Text, Warning::Person],
            reviewed_at: time(7_000),
            model: "claude-haiku-5-5".into(),
        };
        assert!(
            db.set_look_line(project.id, first.id, "x").is_err(),
            "nothing to edit before a review"
        );
        assert!(db.save_review(project.id, first.id, &review).unwrap());
        let again = CandidateReview {
            fit: 1,
            ..review.clone()
        };
        assert!(
            !db.save_review(project.id, first.id, &again).unwrap(),
            "a review is written once"
        );
        let held = &db.candidates(project.id).unwrap()[0];
        assert_eq!(held.review.as_ref(), Some(&review));
        db.set_look_line(project.id, first.id, "black and white")
            .unwrap();
        assert_eq!(
            db.candidates(project.id).unwrap()[0]
                .review
                .as_ref()
                .unwrap()
                .look,
            "black and white"
        );
        // A row added with its review (a version, a package) keeps it.
        let mut copied = candidate(project.id, 2);
        copied.review = Some(review.clone());
        db.add_candidates(std::slice::from_ref(&copied)).unwrap();
        assert_eq!(db.candidates(project.id).unwrap()[1].review, Some(review));
        // The state change of an update leaves the review alone.
        let mut changed = db.candidates(project.id).unwrap()[0].clone();
        changed.state = CandidateState::Rejected;
        db.update_candidate(&changed).unwrap();
        assert!(db.candidates(project.id).unwrap()[0].review.is_some());
    }

    #[test]
    fn a_crafted_stored_review_holds_back_and_is_cleaned() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let first = candidate(project.id, 1);
        db.add_candidates(std::slice::from_ref(&first)).unwrap();
        let review = CandidateReview {
            summary: "s".into(),
            look: "l".into(),
            fit: 50,
            reason: "r".into(),
            illustrates: Vec::new(),
            warnings: Vec::new(),
            reviewed_at: time(7_000),
            model: "m".into(),
        };
        assert!(db.save_review(project.id, first.id, &review).unwrap());
        let held = |db: &Database| {
            db.candidates(project.id).unwrap()[0]
                .review
                .clone()
                .unwrap()
        };
        assert!(held(&db).warnings.is_empty(), "none stored as none");
        for (stored, look) in [
            (Some("Logo"), "two\nlines https://example.com/a"),
            (Some("logo;text"), "fine"),
            (None, "fine"),
        ] {
            db.conn()
                .execute(
                    "UPDATE media_candidate SET warnings = ?1, look_line = ?2 WHERE id = ?3",
                    rusqlite::params![stored, look, first.id.to_string()],
                )
                .unwrap();
            let read = held(&db);
            assert_eq!(read.warnings, Warning::OF_THE_REVIEW.to_vec(), "{stored:?}");
            assert!(!read.look.contains('\n') && !read.look.contains("https"));
        }
    }

    #[test]
    fn candidates_round_trip_and_change_state() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        let mut first = candidate(project.id, 1);
        let mut footage = candidate(project.id, 2);
        footage.kind = FoundKind::Footage;
        footage.seconds = Some(12.5);
        footage.preview = Some("https://thumb.wikimedia.org/2/1280px-2.jpg".into());
        db.add_candidates(&[first.clone(), footage.clone()])
            .unwrap();
        assert_eq!(
            db.candidates(project.id).unwrap(),
            vec![first.clone(), footage]
        );

        first.state = CandidateState::Rejected;
        db.update_candidate(&first).unwrap();
        assert_eq!(
            db.candidates(project.id).unwrap()[0].state,
            CandidateState::Rejected
        );

        // A found asset made from it; removing the asset forgets it.
        let asset = MediaAsset {
            id: MediaAssetId::new(),
            project: project.id,
            owner: project.owner,
            kind: MediaKind::Picture,
            source: AssetSource::Found,
            file: "a".repeat(64) + ".jpg",
            name: "Picture 1".into(),
            duration: Duration::ZERO,
            picture: Some(PictureSize::new(4000, 3000)),
            imported_at: time(5_000),
        };
        let record = LicenceRecord {
            id: LicenceRecordId::new(),
            project: project.id,
            asset: asset.id,
            bank: "wikimedia-commons".into(),
            result_id: "1".into(),
            page: first.page.clone(),
            raw_licence: first.raw_licence.clone(),
            title: first.title.clone(),
            author: first.author.clone(),
            author_page: None,
            licence: first.licence,
            stated: first.stated.clone(),
            mapping: None,
            credit_line: "Picture 1 by Someone".into(),
            conditions: first.licence.conditions(),
            found_at: first.found_at,
            downloaded_at: time(5_000),
            size: 10,
            checksum: "a".repeat(64),
        };
        db.save_found_asset(&asset, &record).unwrap();
        first.state = CandidateState::Approved;
        first.asset = Some(asset.id);
        db.update_candidate(&first).unwrap();
        assert_eq!(db.candidates(project.id).unwrap()[0].asset, Some(asset.id));
        db.remove_media_asset(project.id, asset.id).unwrap();
        assert_eq!(db.candidates(project.id).unwrap()[0].asset, None);
    }

    #[test]
    fn the_tally_and_the_switches_round_trip() {
        let db = Database::open_in_memory().unwrap();
        let project = project(&db);
        assert_eq!(db.search_tally(project.id).unwrap(), SearchTally::default());
        let tally = SearchTally {
            added: 7,
            left_out: LeftOutCount {
                licence: 12,
                networks: 3,
                hosts: 1,
                known: 4,
            },
            failed: vec![
                (BankCode::Openverse, BankFailure::Limit),
                (BankCode::Pexels, BankFailure::NoKey),
            ],
            finished_at: Some(time(9_000)),
        };
        db.save_search_tally(project.id, &tally).unwrap();
        db.save_search_tally(project.id, &tally).unwrap();
        assert_eq!(db.search_tally(project.id).unwrap(), tally);

        assert!(db.bank_switches(project.owner).unwrap().is_empty());
        db.set_bank_switch(project.owner, BankCode::Nasa, false)
            .unwrap();
        db.set_bank_switch(project.owner, BankCode::Pexels, true)
            .unwrap();
        db.set_bank_switch(project.owner, BankCode::Nasa, true)
            .unwrap();
        assert_eq!(
            db.bank_switches(project.owner).unwrap(),
            vec![(BankCode::Nasa, true), (BankCode::Pexels, true)]
        );
    }
}
