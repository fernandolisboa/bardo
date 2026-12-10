//! What a frame of found media may reach (#444, docs/spec/dossier.md
//! *Found scenes in the plan*, ADR-0056 point 9): a found picture or a
//! frame of found footage never goes to a model that draws. It goes to a
//! video model only as the start or end frame of a bridge (or, from #446,
//! a follow-on clip), and only when its licence allows changes, it is not
//! a declared import other than *my own*, and it was reviewed and is not
//! warned of an identifiable person or a minor. A clip made from such a
//! frame is a **derived clip**, linked to the licence records it came from.

use std::collections::HashSet;

use crate::{AssetSource, LicenceRecordId, MediaAsset, MediaCandidate, MediaRights, Warning};

/// Why a frame of a file may not go to a video model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameRefusal {
    /// Its licence does not allow changes, or its record is missing.
    LicenceForbidsChanges,
    /// A declared import other than *my own*: its basis covers showing
    /// it, not having a model change it.
    DeclaredImport,
    /// The media review has not read it.
    NotReviewed,
    /// The media review warned of an identifiable person or a minor.
    PersonOrMinor,
}

impl FrameRefusal {
    pub const ALL: [FrameRefusal; 4] = [
        FrameRefusal::LicenceForbidsChanges,
        FrameRefusal::DeclaredImport,
        FrameRefusal::NotReviewed,
        FrameRefusal::PersonOrMinor,
    ];
}

/// What a project holds that decides where its frames may go.
#[derive(Debug, Clone, Copy)]
pub struct FrameRights<'a> {
    pub assets: &'a [MediaAsset],
    pub rights: &'a MediaRights,
    pub candidates: &'a [MediaCandidate],
}

impl FrameRights<'_> {
    /// Why a frame of `file` may not go to a video model; `None` when it
    /// may: a drawing, a model's clip, the user's own media, or found
    /// media under the rules above. A derived clip's frames go where the
    /// records it came from allow.
    pub fn refusal(&self, file: &str) -> Option<FrameRefusal> {
        if self.rights.derived.iter().any(|link| link.file == file) {
            // A record that cannot be found forbids, as for a found asset.
            let forbids = self.derived_records(file).iter().any(|id| {
                self.rights
                    .licences
                    .iter()
                    .find(|record| record.id == *id)
                    .is_none_or(|record| !record.licence.terms().changes)
            });
            return forbids.then_some(FrameRefusal::LicenceForbidsChanges);
        }
        let asset = self.assets.iter().find(|asset| asset.file == file)?;
        if asset.source == AssetSource::Found {
            let Some(record) = self
                .rights
                .licences
                .iter()
                .find(|record| record.asset == asset.id)
            else {
                return Some(FrameRefusal::LicenceForbidsChanges);
            };
            if !record.licence.terms().changes {
                return Some(FrameRefusal::LicenceForbidsChanges);
            }
            let review = self
                .candidates
                .iter()
                .find(|candidate| candidate.asset == Some(asset.id))
                .and_then(|candidate| candidate.review.as_ref());
            return match review {
                None => Some(FrameRefusal::NotReviewed),
                Some(review)
                    if review
                        .warnings
                        .iter()
                        .any(|warning| matches!(warning, Warning::Person | Warning::Minor)) =>
                {
                    Some(FrameRefusal::PersonOrMinor)
                }
                Some(_) => None,
            };
        }
        let declared_other = self
            .rights
            .declarations
            .iter()
            .any(|declaration| declaration.asset == asset.id && !declaration.basis.is_my_own());
        declared_other.then_some(FrameRefusal::DeclaredImport)
    }

    /// The licence records a clip made from a frame of `file` comes from:
    /// the found asset's, or those of the derived clip it is a frame of.
    pub fn records_of(&self, file: &str) -> Vec<LicenceRecordId> {
        let derived = self.derived_records(file);
        if !derived.is_empty() {
            return derived;
        }
        self.assets
            .iter()
            .filter(|asset| asset.file == file && asset.source == AssetSource::Found)
            .flat_map(|asset| {
                self.rights
                    .licences
                    .iter()
                    .filter(move |record| record.asset == asset.id)
                    .map(|record| record.id)
            })
            .collect()
    }

    /// The records of every file in `files`, each once, in order.
    pub fn records_of_all<'f>(
        &self,
        files: impl IntoIterator<Item = &'f str>,
    ) -> Vec<LicenceRecordId> {
        let mut seen = HashSet::new();
        files
            .into_iter()
            .flat_map(|file| self.records_of(file))
            .filter(|id| seen.insert(*id))
            .collect()
    }

    fn derived_records(&self, file: &str) -> Vec<LicenceRecordId> {
        self.rights
            .derived
            .iter()
            .filter(|link| link.file == file)
            .map(|link| link.record)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::{
        Basis, BasisKind, CandidateReview, Declaration, DerivedLink, LicenceCode, LicenceRecord,
        MediaAssetId, MediaKind, ProfileId, VideoProjectId,
    };

    fn asset(project: VideoProjectId, file: &str, source: AssetSource) -> MediaAsset {
        MediaAsset {
            id: MediaAssetId::new(),
            project,
            owner: ProfileId::new(),
            kind: MediaKind::Video,
            source,
            file: file.into(),
            name: file.into(),
            duration: Duration::from_secs(5),
            picture: None,
            imported_at: SystemTime::UNIX_EPOCH,
        }
    }

    fn record(asset: &MediaAsset) -> LicenceRecord {
        LicenceRecord {
            id: LicenceRecordId::new(),
            project: asset.project,
            asset: asset.id,
            bank: "openverse".into(),
            result_id: "1".into(),
            page: "https://example.org/1".into(),
            raw_licence: "cc-by".into(),
            title: "Launch".into(),
            author: "Someone".into(),
            author_page: None,
            licence: LicenceCode::CcBy(crate::CcVersion::V4_0),
            stated: vec![LicenceCode::CcBy(crate::CcVersion::V4_0)],
            mapping: None,
            credit_line: String::new(),
            conditions: Vec::new(),
            found_at: SystemTime::UNIX_EPOCH,
            downloaded_at: SystemTime::UNIX_EPOCH,
            size: 1,
            checksum: String::new(),
        }
    }

    fn candidate(project: VideoProjectId) -> MediaCandidate {
        MediaCandidate {
            id: crate::CandidateId::new(),
            project,
            bank: crate::BankCode::Openverse,
            result_id: "1".into(),
            kind: crate::FoundKind::Footage,
            page: "https://example.org/1".into(),
            file: "https://example.org/1.mp4".into(),
            thumbnail: "https://example.org/1.jpg".into(),
            preview: None,
            title: "Launch".into(),
            author: "Someone".into(),
            author_page: None,
            width: None,
            height: None,
            seconds: Some(5.0),
            licence: LicenceCode::CcBy(crate::CcVersion::V4_0),
            stated: Vec::new(),
            raw_licence: "cc-by".into(),
            restrictions: Vec::new(),
            term: "rocket".into(),
            state: crate::CandidateState::Approved,
            found_at: SystemTime::UNIX_EPOCH,
            asset: None,
            review: None,
        }
    }

    fn review(warnings: Vec<Warning>) -> CandidateReview {
        CandidateReview {
            summary: "A rocket".into(),
            look: String::new(),
            fit: 80,
            reason: String::new(),
            illustrates: Vec::new(),
            warnings,
            reviewed_at: SystemTime::UNIX_EPOCH,
            model: "quick".into(),
        }
    }

    #[test]
    fn a_found_frame_reaches_a_video_model_only_reviewed_and_unwarned() {
        let project = VideoProjectId::new();
        let found = asset(project, "found.mp4", AssetSource::Found);
        let own = asset(project, "own.mp4", AssetSource::Imported);
        let kit = asset(project, "kit.mp4", AssetSource::Imported);
        let licence = record(&found);
        let rights = MediaRights {
            licences: vec![licence.clone()],
            declarations: vec![
                Declaration {
                    asset: own.id,
                    project,
                    basis: Basis::of(BasisKind::MyOwn, ""),
                    credit_line: String::new(),
                    notice: String::new(),
                    declared_at: SystemTime::UNIX_EPOCH,
                },
                Declaration {
                    asset: kit.id,
                    project,
                    basis: Basis::of(BasisKind::PressKit, "https://example.org/kit"),
                    credit_line: "Studio".into(),
                    notice: String::new(),
                    declared_at: SystemTime::UNIX_EPOCH,
                },
            ],
            derived: vec![DerivedLink {
                project,
                file: "bridge.mp4".into(),
                record: licence.id,
            }],
            on_screen: Vec::new(),
        };
        let assets = [found.clone(), own, kit];
        let mut candidate = candidate(project);
        candidate.asset = Some(found.id);
        let check = |candidates: &[MediaCandidate], file: &str| {
            FrameRights {
                assets: &assets,
                rights: &rights,
                candidates,
            }
            .refusal(file)
        };
        assert_eq!(
            check(std::slice::from_ref(&candidate), "found.mp4"),
            Some(FrameRefusal::NotReviewed)
        );
        candidate.review = Some(review(vec![Warning::Minor]));
        assert_eq!(
            check(std::slice::from_ref(&candidate), "found.mp4"),
            Some(FrameRefusal::PersonOrMinor)
        );
        candidate.review = Some(review(vec![Warning::Text, Warning::Logo]));
        let candidates = [candidate];
        assert_eq!(check(&candidates, "found.mp4"), None);
        assert_eq!(check(&candidates, "own.mp4"), None, "my own goes anywhere");
        assert_eq!(
            check(&candidates, "kit.mp4"),
            Some(FrameRefusal::DeclaredImport)
        );
        assert_eq!(check(&candidates, "scene-1.png"), None, "a drawing");
        assert_eq!(
            check(&candidates, "bridge.mp4"),
            None,
            "derived under CC BY"
        );

        let rights_of = FrameRights {
            assets: &assets,
            rights: &rights,
            candidates: &candidates,
        };
        assert_eq!(rights_of.records_of("found.mp4"), vec![licence.id]);
        assert_eq!(rights_of.records_of("bridge.mp4"), vec![licence.id]);
        assert!(rights_of.records_of("own.mp4").is_empty());
        assert_eq!(
            rights_of.records_of_all(["found.mp4", "bridge.mp4", "own.mp4"]),
            vec![licence.id],
            "each record once"
        );
    }
}
