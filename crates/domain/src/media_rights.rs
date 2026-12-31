//! What a project may do with media it did not make (#439,
//! docs/spec/dossier.md *Licence record*, *Declared import*, *Derived
//! clip*, ADR-0056 points 5, 6 and 8).
//!
//! - A **found** asset (an approved candidate of a media bank, downloaded
//!   into the project folder) keeps a [`LicenceRecord`], made when it is
//!   downloaded and never changed.
//! - A **declared import** is a file the user brings in with a [`Basis`]
//!   they declare, a credit line and a notice. Bardo keeps the
//!   declaration and its time and shows what it asks; it does not judge
//!   it. A file imported the way it was before is the user's own unless
//!   they declare another basis for it.
//! - A **derived clip** (a bridge or a follow-on clip a video model made
//!   from a found frame) keeps a [`DerivedLink`] to each licence record it
//!   came from.
//!
//! Since attribution reaches every post (#442), found footage and declared
//! imports join the media bin; pictures stay out of it until found scenes
//! give stills a place on the cut (#444) ([`reaches_the_bin`]). An asset
//! may also carry its credit on screen while it plays.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{
    AssetSource, LicenceCode, LicenceCondition, MediaAsset, MediaAssetId, MediaKind,
    RepositoryError, VideoProjectId,
};

uuid_id!(
    /// Identifies one licence record.
    LicenceRecordId
);

/// How a custom bank's description mapped a licence: the description's
/// claim, kept with the raw value it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenceMapping {
    /// The description's name and version.
    pub description: String,
    pub version: String,
    /// The bank's own value the description mapped.
    pub raw_value: String,
}

/// What Bardo keeps about a found asset, unchanged after it is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenceRecord {
    pub id: LicenceRecordId,
    pub project: VideoProjectId,
    /// The found asset it was made for.
    pub asset: MediaAssetId,
    /// The bank's code (a built-in's) or a custom bank's name.
    pub bank: String,
    /// The result's id in the bank.
    pub result_id: String,
    /// The result's page.
    pub page: String,
    /// The bank's licence metadata, as it came.
    pub raw_licence: String,
    pub title: String,
    pub author: String,
    pub author_page: Option<String>,
    /// The licence it is used under: the offered one that asks least.
    pub licence: LicenceCode,
    /// Every licence the result stated that Bardo knows, `licence` first.
    pub stated: Vec<LicenceCode>,
    /// For a custom bank, how its description mapped the licence.
    pub mapping: Option<LicenceMapping>,
    pub credit_line: String,
    /// The licence's conditions when it was downloaded.
    pub conditions: Vec<LicenceCondition>,
    pub found_at: SystemTime,
    pub downloaded_at: SystemTime,
    /// The downloaded file's size in bytes and SHA-256, in lowercase hex.
    pub size: u64,
    pub checksum: String,
}

/// Why a licence record cannot be kept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LicenceRecordError {
    #[error("a licence record is for a found asset of its own project")]
    NotFound,
    #[error("the page is not an http or https address")]
    Page,
    #[error("the checksum is not a SHA-256 in lowercase hex")]
    Checksum,
    #[error("the licence is not among the ones the result stated")]
    Licence,
}

impl LicenceRecord {
    /// Checks the record against the asset it is made for: a found asset
    /// of the same project, an address for its page, a whole checksum,
    /// and its licence among the ones stated.
    pub fn check(&self, asset: &MediaAsset) -> Result<(), LicenceRecordError> {
        if asset.source != AssetSource::Found
            || asset.id != self.asset
            || asset.project != self.project
        {
            return Err(LicenceRecordError::NotFound);
        }
        if !web_address(&self.page)
            || self
                .author_page
                .as_deref()
                .is_some_and(|page| !web_address(page))
        {
            return Err(LicenceRecordError::Page);
        }
        if self.checksum.len() != 64
            || !self
                .checksum
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(LicenceRecordError::Checksum);
        }
        if self.stated.first() != Some(&self.licence) {
            return Err(LicenceRecordError::Licence);
        }
        Ok(())
    }
}

/// Whether `text` is an `http` or `https` address with a host.
fn web_address(text: &str) -> bool {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        !rest.is_empty()
            && !rest.starts_with('/')
            && !text.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

/// The kinds of basis a declared import may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BasisKind {
    /// The publisher's content rules, with their address.
    PublisherRules,
    /// A press kit, with its address.
    PressKit,
    /// Permission granted, by whom (typed).
    Permission,
    /// The user's own material.
    MyOwn,
    /// Something else, typed.
    Other,
    /// Commentary or criticism of the work typed beside it (#479).
    Commentary,
}

impl BasisKind {
    pub const ALL: [BasisKind; 6] = [
        BasisKind::PublisherRules,
        BasisKind::PressKit,
        BasisKind::Permission,
        BasisKind::MyOwn,
        BasisKind::Commentary,
        BasisKind::Other,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            BasisKind::PublisherRules => "publisher-rules",
            BasisKind::PressKit => "press-kit",
            BasisKind::Permission => "permission",
            BasisKind::MyOwn => "my-own",
            BasisKind::Other => "other",
            BasisKind::Commentary => "commentary",
        }
    }

    pub fn from_code(code: &str) -> Option<BasisKind> {
        BasisKind::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// What it needs typed beside it, if anything.
    pub fn detail(self) -> Option<BasisDetail> {
        match self {
            BasisKind::PublisherRules | BasisKind::PressKit => Some(BasisDetail::Address),
            BasisKind::Permission => Some(BasisDetail::GrantedBy),
            BasisKind::Other => Some(BasisDetail::What),
            BasisKind::Commentary => Some(BasisDetail::Work),
            BasisKind::MyOwn => None,
        }
    }

    /// Whether a file of `kind` may be declared on it: a picture has no
    /// stretch to pick, so commentary takes footage only.
    pub fn takes(self, kind: MediaKind) -> bool {
        declarable(kind) && (self != BasisKind::Commentary || kind == MediaKind::Video)
    }
}

/// What a basis needs typed beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BasisDetail {
    /// An `http` or `https` address.
    Address,
    /// Who granted the permission.
    GrantedBy,
    /// What the basis is.
    What,
    /// The work commented on: title, author, year.
    Work,
}

impl BasisDetail {
    /// The most characters it holds: a work starts the credit line.
    pub fn most(self) -> usize {
        match self {
            BasisDetail::Work => CREDIT_LINE_MAX,
            BasisDetail::Address | BasisDetail::GrantedBy | BasisDetail::What => BASIS_DETAIL_MAX,
        }
    }
}

/// The basis a declared import is used on, with what it needs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Basis {
    PublisherRules { address: String },
    PressKit { address: String },
    Permission { by: String },
    MyOwn,
    Other { what: String },
    Commentary { work: String },
}

impl Basis {
    pub fn kind(&self) -> BasisKind {
        match self {
            Basis::PublisherRules { .. } => BasisKind::PublisherRules,
            Basis::PressKit { .. } => BasisKind::PressKit,
            Basis::Permission { .. } => BasisKind::Permission,
            Basis::MyOwn => BasisKind::MyOwn,
            Basis::Other { .. } => BasisKind::Other,
            Basis::Commentary { .. } => BasisKind::Commentary,
        }
    }

    /// What was typed beside it (empty for *my own*).
    pub fn detail(&self) -> &str {
        match self {
            Basis::PublisherRules { address } | Basis::PressKit { address } => address,
            Basis::Permission { by } => by,
            Basis::Other { what } => what,
            Basis::Commentary { work } => work,
            Basis::MyOwn => "",
        }
    }

    /// Builds a basis from its kind and what was typed beside it, as
    /// stored.
    pub fn of(kind: BasisKind, detail: &str) -> Basis {
        let detail = detail.to_owned();
        match kind {
            BasisKind::PublisherRules => Basis::PublisherRules { address: detail },
            BasisKind::PressKit => Basis::PressKit { address: detail },
            BasisKind::Permission => Basis::Permission { by: detail },
            BasisKind::MyOwn => Basis::MyOwn,
            BasisKind::Other => Basis::Other { what: detail },
            BasisKind::Commentary => Basis::Commentary { work: detail },
        }
    }

    /// Whether the file is the user's own: the only basis under which it
    /// may be changed by a model, and the only one that reaches the media
    /// bin before attribution (#442).
    pub fn is_my_own(&self) -> bool {
        matches!(self, Basis::MyOwn)
    }

    /// Whether it is commentary or criticism: the file goes on the cut in
    /// excerpts only (#479).
    pub fn is_commentary(&self) -> bool {
        matches!(self, Basis::Commentary { .. })
    }
}

/// The most a basis's detail, a credit line and a notice may hold, in
/// characters.
pub const BASIS_DETAIL_MAX: usize = 300;
pub const CREDIT_LINE_MAX: usize = 200;
pub const NOTICE_MAX: usize = 300;

/// A declaration as the user types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclarationDraft {
    pub basis: BasisKind,
    /// The address, who granted the permission, or what the basis is.
    pub detail: String,
    pub credit_line: String,
    pub notice: String,
    /// The user ticked that they may use the file on this basis.
    pub confirmed: bool,
}

/// Why a declaration cannot be kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DeclarationError {
    #[error("the declaration is not confirmed")]
    NotConfirmed,
    #[error("the basis needs an http or https address")]
    Address,
    #[error("the basis needs who granted the permission")]
    GrantedBy,
    #[error("the basis needs what it is")]
    What,
    #[error("the basis needs the work commented on")]
    Work,
    #[error("what was typed beside the basis is too long")]
    DetailTooLong,
    #[error("the work is too long")]
    WorkTooLong,
    #[error("a declared import other than your own needs a credit line")]
    CreditLine,
    #[error("the credit line is too long")]
    CreditLineTooLong,
    #[error("the notice is too long")]
    NoticeTooLong,
}

/// A declared import's declaration: kept with its time, never judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub asset: MediaAssetId,
    pub project: VideoProjectId,
    pub basis: Basis,
    pub credit_line: String,
    pub notice: String,
    /// When the user confirmed it.
    pub declared_at: SystemTime,
}

/// `text` on one line, its runs of white space made one space, trimmed.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Declaration {
    /// The declaration `draft` makes for `asset` of `project`: confirmed,
    /// with what its basis needs, a credit line unless it is the user's
    /// own, and every field within its limit.
    pub fn new(
        asset: MediaAssetId,
        project: VideoProjectId,
        draft: &DeclarationDraft,
        at: SystemTime,
    ) -> Result<Declaration, DeclarationError> {
        let (basis, credit_line, notice) = check_declaration(draft)?;
        Ok(Declaration {
            asset,
            project,
            basis,
            credit_line,
            notice,
            declared_at: at,
        })
    }

    /// The draft that shows it again, to change it.
    pub fn draft(&self) -> DeclarationDraft {
        DeclarationDraft {
            basis: self.basis.kind(),
            detail: self.basis.detail().to_owned(),
            credit_line: self.credit_line.clone(),
            notice: self.notice.clone(),
            confirmed: false,
        }
    }
}

/// What a declaration keeps of `draft`, under the rules every declared
/// import follows: its basis, credit line and notice.
pub(crate) fn check_declaration(
    draft: &DeclarationDraft,
) -> Result<(Basis, String, String), DeclarationError> {
    if !draft.confirmed {
        return Err(DeclarationError::NotConfirmed);
    }
    let detail = one_line(&draft.detail);
    let credit_line = one_line(&draft.credit_line);
    let notice = one_line(&draft.notice);
    match draft.basis.detail() {
        Some(BasisDetail::Address) if !web_address(&detail) => {
            return Err(DeclarationError::Address);
        }
        Some(BasisDetail::GrantedBy) if detail.is_empty() => {
            return Err(DeclarationError::GrantedBy);
        }
        Some(BasisDetail::What) if detail.is_empty() => {
            return Err(DeclarationError::What);
        }
        Some(BasisDetail::Work) if detail.is_empty() => {
            return Err(DeclarationError::Work);
        }
        _ => {}
    }
    if let Some(kind) = draft.basis.detail()
        && detail.chars().count() > kind.most()
    {
        return Err(match kind {
            BasisDetail::Work => DeclarationError::WorkTooLong,
            _ => DeclarationError::DetailTooLong,
        });
    }
    if credit_line.is_empty() && draft.basis != BasisKind::MyOwn {
        return Err(DeclarationError::CreditLine);
    }
    if credit_line.chars().count() > CREDIT_LINE_MAX {
        return Err(DeclarationError::CreditLineTooLong);
    }
    if notice.chars().count() > NOTICE_MAX {
        return Err(DeclarationError::NoticeTooLong);
    }
    let detail = if draft.basis.detail().is_some() {
        detail
    } else {
        String::new()
    };
    Ok((Basis::of(draft.basis, &detail), credit_line, notice))
}

/// The kinds a declared import may be: pictures and footage.
pub fn declarable(kind: MediaKind) -> bool {
    matches!(kind, MediaKind::Picture | MediaKind::Video)
}

/// Whether `asset` may be in the media bin and on the timeline now: any
/// footage or sound, found and declared included, since every post credits
/// it (#442); not a picture, which waits for found scenes (#444).
/// `declaration` is the asset's, if it has one: it no longer decides.
pub fn reaches_the_bin(asset: &MediaAsset, _declaration: Option<&Declaration>) -> bool {
    asset.kind != MediaKind::Picture
}

/// Whether `asset` has a credit to show on screen while it plays: a found
/// asset, or a declared import other than the user's own.
pub fn creditable(asset: &MediaAsset, rights: &MediaRights) -> bool {
    asset.source == AssetSource::Found
        || rights
            .declarations
            .iter()
            .any(|declaration| declaration.asset == asset.id && !declaration.basis.is_my_own())
}

/// A derived clip's link to a licence record it came from. A clip is
/// named by its file in the project folder, which an AI bridge keeps when
/// it becomes an asset.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DerivedLink {
    pub project: VideoProjectId,
    pub file: String,
    pub record: LicenceRecordId,
}

/// A project's licence records, declarations and derived links: what a
/// version in another language copies with its media.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaRights {
    pub licences: Vec<LicenceRecord>,
    pub declarations: Vec<Declaration>,
    pub derived: Vec<DerivedLink>,
    /// The assets whose credit shows on screen while they play (#442,
    /// *Credit on screen while it plays*), off unless listed.
    pub on_screen: Vec<MediaAssetId>,
}

impl MediaRights {
    /// What `version` keeps of these when its media are copies of the
    /// source's, `ids` naming each copied asset's new id: every record and
    /// declaration of a copied asset, under its new ids, and every derived
    /// link to a record it keeps. Files keep their names.
    pub fn copied(
        &self,
        version: VideoProjectId,
        ids: &HashMap<MediaAssetId, MediaAssetId>,
    ) -> MediaRights {
        let mut records: HashMap<LicenceRecordId, LicenceRecordId> = HashMap::new();
        let licences = self
            .licences
            .iter()
            .filter_map(|record| {
                let asset = *ids.get(&record.asset)?;
                let id = LicenceRecordId::new();
                records.insert(record.id, id);
                Some(LicenceRecord {
                    id,
                    project: version,
                    asset,
                    ..record.clone()
                })
            })
            .collect();
        let declarations = self
            .declarations
            .iter()
            .filter_map(|declaration| {
                Some(Declaration {
                    asset: *ids.get(&declaration.asset)?,
                    project: version,
                    ..declaration.clone()
                })
            })
            .collect();
        let derived = self
            .derived
            .iter()
            .filter_map(|link| {
                Some(DerivedLink {
                    project: version,
                    file: link.file.clone(),
                    record: *records.get(&link.record)?,
                })
            })
            .collect();
        let on_screen = self
            .on_screen
            .iter()
            .filter_map(|asset| ids.get(asset).copied())
            .collect();
        MediaRights {
            licences,
            declarations,
            derived,
            on_screen,
        }
    }
}

/// Persistence port for licence records, declarations and derived links.
pub trait MediaRightsRepository: Send + Sync {
    /// The project's licence records, declarations and derived links.
    fn media_rights(&self, project: VideoProjectId) -> Result<MediaRights, RepositoryError>;

    /// Saves a found asset and its licence record together. A record is
    /// never changed: saving one with an id already kept fails.
    fn save_found_asset(
        &self,
        asset: &MediaAsset,
        record: &LicenceRecord,
    ) -> Result<(), RepositoryError>;

    /// Saves a newly imported asset and its declaration together.
    fn save_declared_import(
        &self,
        asset: &MediaAsset,
        declaration: &Declaration,
    ) -> Result<(), RepositoryError>;

    /// Keeps `declaration` for its asset, in place of any before it.
    fn declare(&self, declaration: &Declaration) -> Result<(), RepositoryError>;

    /// Removes an asset of `project` and what is kept about it. A found
    /// asset a derived clip links to stays, and this fails.
    fn remove_media_asset(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<(), RepositoryError>;

    /// Links the clip `file` of `project` to the records it came from.
    fn link_derived_clip(
        &self,
        project: VideoProjectId,
        file: &str,
        records: &[LicenceRecordId],
    ) -> Result<(), RepositoryError>;

    /// Turns *Credit on screen while it plays* on or off for `asset` of
    /// `project`.
    fn set_credit_on_screen(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
        on: bool,
    ) -> Result<(), RepositoryError>;
}

impl<T: MediaRightsRepository + ?Sized> MediaRightsRepository for Arc<T> {
    fn media_rights(&self, project: VideoProjectId) -> Result<MediaRights, RepositoryError> {
        (**self).media_rights(project)
    }

    fn save_found_asset(
        &self,
        asset: &MediaAsset,
        record: &LicenceRecord,
    ) -> Result<(), RepositoryError> {
        (**self).save_found_asset(asset, record)
    }

    fn save_declared_import(
        &self,
        asset: &MediaAsset,
        declaration: &Declaration,
    ) -> Result<(), RepositoryError> {
        (**self).save_declared_import(asset, declaration)
    }

    fn declare(&self, declaration: &Declaration) -> Result<(), RepositoryError> {
        (**self).declare(declaration)
    }

    fn remove_media_asset(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<(), RepositoryError> {
        (**self).remove_media_asset(project, asset)
    }

    fn link_derived_clip(
        &self,
        project: VideoProjectId,
        file: &str,
        records: &[LicenceRecordId],
    ) -> Result<(), RepositoryError> {
        (**self).link_derived_clip(project, file, records)
    }

    fn set_credit_on_screen(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
        on: bool,
    ) -> Result<(), RepositoryError> {
        (**self).set_credit_on_screen(project, asset, on)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{CcVersion, PictureSize, ProfileId};

    fn asset(kind: MediaKind, source: AssetSource) -> MediaAsset {
        let id = MediaAssetId::new();
        MediaAsset {
            id,
            project: VideoProjectId::new(),
            owner: ProfileId::new(),
            kind,
            source,
            file: MediaAsset::file_name(id, "x.jpg"),
            name: "x.jpg".into(),
            duration: if kind == MediaKind::Picture {
                Duration::ZERO
            } else {
                Duration::from_secs(3)
            },
            picture: (kind != MediaKind::Audio).then(|| PictureSize::new(1920, 1080)),
            imported_at: SystemTime::UNIX_EPOCH,
        }
    }

    fn record(asset: &MediaAsset) -> LicenceRecord {
        let licence = LicenceCode::CcBy(CcVersion::V4_0);
        LicenceRecord {
            id: LicenceRecordId::new(),
            project: asset.project,
            asset: asset.id,
            bank: "wikimedia-commons".into(),
            result_id: "M123".into(),
            page: "https://commons.wikimedia.org/wiki/File:Saturn.jpg".into(),
            raw_licence: r#"{"LicenseShortName":"CC BY 4.0"}"#.into(),
            title: "Saturn".into(),
            author: "A. Photographer".into(),
            author_page: Some("https://commons.wikimedia.org/wiki/User:A".into()),
            licence,
            stated: vec![licence, LicenceCode::CcBySa(CcVersion::V4_0)],
            mapping: None,
            credit_line: "Saturn, A. Photographer".into(),
            conditions: licence.conditions(),
            found_at: SystemTime::UNIX_EPOCH,
            downloaded_at: SystemTime::UNIX_EPOCH,
            size: 1234,
            checksum: "a".repeat(64),
        }
    }

    fn draft(basis: BasisKind, detail: &str, credit: &str) -> DeclarationDraft {
        DeclarationDraft {
            basis,
            detail: detail.into(),
            credit_line: credit.into(),
            notice: String::new(),
            confirmed: true,
        }
    }

    fn declare(draft: &DeclarationDraft) -> Result<Declaration, DeclarationError> {
        Declaration::new(
            MediaAssetId::new(),
            VideoProjectId::new(),
            draft,
            SystemTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn a_record_belongs_to_a_found_asset_and_keeps_a_whole_checksum() {
        let found = asset(MediaKind::Picture, AssetSource::Found);
        let good = record(&found);
        assert_eq!(good.check(&found), Ok(()));

        let imported = asset(MediaKind::Video, AssetSource::Imported);
        assert_eq!(
            record(&imported).check(&imported),
            Err(LicenceRecordError::NotFound)
        );
        let other = asset(MediaKind::Picture, AssetSource::Found);
        assert_eq!(good.check(&other), Err(LicenceRecordError::NotFound));

        for page in [
            "javascript:alert(1)",
            "ftp://x",
            "https://",
            "https:///a",
            "https://a b",
        ] {
            let bad = LicenceRecord {
                page: page.into(),
                ..good.clone()
            };
            assert_eq!(bad.check(&found), Err(LicenceRecordError::Page), "{page}");
        }
        let bad_author = LicenceRecord {
            author_page: Some("file:///c:/x".into()),
            ..good.clone()
        };
        assert_eq!(bad_author.check(&found), Err(LicenceRecordError::Page));
        for checksum in ["A".repeat(64), "a".repeat(63), "g".repeat(64)] {
            let bad = LicenceRecord {
                checksum,
                ..good.clone()
            };
            assert_eq!(bad.check(&found), Err(LicenceRecordError::Checksum));
        }
        let bad = LicenceRecord {
            stated: vec![LicenceCode::Cc0],
            ..good
        };
        assert_eq!(bad.check(&found), Err(LicenceRecordError::Licence));
    }

    #[test]
    fn each_basis_asks_for_what_it_needs() {
        use BasisKind as K;
        assert_eq!(
            declare(&draft(K::PublisherRules, "", "© Studio")),
            Err(DeclarationError::Address)
        );
        assert_eq!(
            declare(&draft(K::PressKit, "press.example.com/kit", "© Studio")),
            Err(DeclarationError::Address)
        );
        assert_eq!(
            declare(&draft(K::Permission, "  ", "© Studio")),
            Err(DeclarationError::GrantedBy)
        );
        assert_eq!(
            declare(&draft(K::Other, "", "© Studio")),
            Err(DeclarationError::What)
        );
        assert_eq!(
            declare(&draft(K::PressKit, "https://press.example.com/kit", "")),
            Err(DeclarationError::CreditLine)
        );
        let kit = declare(&draft(
            K::PressKit,
            " https://press.example.com/kit ",
            "© Studio",
        ))
        .unwrap();
        assert_eq!(
            kit.basis,
            Basis::PressKit {
                address: "https://press.example.com/kit".into()
            }
        );
        let by = declare(&draft(K::Permission, "The\n studio", "© Studio")).unwrap();
        assert_eq!(by.basis.detail(), "The studio");

        // My own needs nothing more, and keeps nothing typed beside it.
        let own = declare(&draft(K::MyOwn, "ignored", "")).unwrap();
        assert_eq!(own.basis, Basis::MyOwn);
        assert!(own.basis.is_my_own());
        assert!(!kit.basis.is_my_own());
        for kind in K::ALL {
            assert_eq!(K::from_code(kind.code()), Some(kind));
        }
    }

    #[test]
    fn a_declaration_is_confirmed_and_within_its_limits() {
        let mut unconfirmed = draft(BasisKind::MyOwn, "", "");
        unconfirmed.confirmed = false;
        assert_eq!(declare(&unconfirmed), Err(DeclarationError::NotConfirmed));

        let long = "x".repeat(BASIS_DETAIL_MAX + 1);
        assert_eq!(
            declare(&draft(BasisKind::Other, &long, "c")),
            Err(DeclarationError::DetailTooLong)
        );
        // A detail left from another basis is not shown, so never refused.
        let own = declare(&draft(BasisKind::MyOwn, &long, "")).unwrap();
        assert_eq!(own.basis, Basis::MyOwn);
        let credit = "é".repeat(CREDIT_LINE_MAX + 1);
        assert_eq!(
            declare(&draft(BasisKind::Other, "fan art", &credit)),
            Err(DeclarationError::CreditLineTooLong)
        );
        let mut noisy = draft(BasisKind::Other, "fan art", "c");
        noisy.notice = "n".repeat(NOTICE_MAX + 1);
        assert_eq!(declare(&noisy), Err(DeclarationError::NoticeTooLong));
        noisy.notice = "Not endorsed by\tthe studio.".into();
        let kept = declare(&noisy).unwrap();
        assert_eq!(kept.notice, "Not endorsed by the studio.");
        let again = kept.draft();
        assert_eq!(again.basis, BasisKind::Other);
        assert_eq!(again.detail, "fan art");
        assert!(!again.confirmed, "a change is confirmed again");
    }

    #[test]
    fn found_footage_and_declared_imports_reach_the_bin_pictures_wait() {
        let footage = asset(MediaKind::Video, AssetSource::Imported);
        assert!(reaches_the_bin(&footage, None));
        let own = Declaration::new(
            footage.id,
            footage.project,
            &draft(BasisKind::MyOwn, "", ""),
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert!(reaches_the_bin(&footage, Some(&own)));
        let kit = Declaration::new(
            footage.id,
            footage.project,
            &draft(BasisKind::PressKit, "https://example.com/kit", "© Studio"),
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        // Every post credits them now (#442).
        assert!(reaches_the_bin(&footage, Some(&kit)));
        let found = asset(MediaKind::Video, AssetSource::Found);
        assert!(reaches_the_bin(&found, None));
        let rights = MediaRights {
            declarations: vec![own.clone()],
            ..MediaRights::default()
        };
        assert!(creditable(&found, &rights));
        assert!(
            !creditable(&footage, &rights),
            "the user's own has no credit"
        );
        let rights = MediaRights {
            declarations: vec![kit.clone()],
            ..MediaRights::default()
        };
        assert!(creditable(&footage, &rights));
        assert!(!reaches_the_bin(
            &asset(MediaKind::Picture, AssetSource::Found),
            None
        ));
        // A picture waits for found scenes, even the user's own.
        let picture = asset(MediaKind::Picture, AssetSource::Imported);
        assert!(!reaches_the_bin(&picture, None));
        assert!(reaches_the_bin(
            &asset(MediaKind::Audio, AssetSource::Generated),
            None
        ));

        assert!(declarable(MediaKind::Picture) && declarable(MediaKind::Video));
        assert!(!declarable(MediaKind::Audio));
    }

    #[test]
    fn a_version_copies_the_rights_of_the_media_it_copies() {
        let found = asset(MediaKind::Picture, AssetSource::Found);
        let left = asset(MediaKind::Picture, AssetSource::Found);
        let footage = asset(MediaKind::Video, AssetSource::Imported);
        let kept = record(&found);
        let dropped = record(&left);
        let declaration = Declaration::new(
            footage.id,
            footage.project,
            &draft(BasisKind::Other, "fan art", "c"),
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let rights = MediaRights {
            licences: vec![kept.clone(), dropped.clone()],
            declarations: vec![declaration.clone()],
            derived: vec![
                DerivedLink {
                    project: found.project,
                    file: "bridge-1.mp4".into(),
                    record: kept.id,
                },
                DerivedLink {
                    project: found.project,
                    file: "bridge-2.mp4".into(),
                    record: dropped.id,
                },
            ],
            on_screen: vec![footage.id, left.id],
        };
        let version = VideoProjectId::new();
        let (new_found, new_footage) = (MediaAssetId::new(), MediaAssetId::new());
        let ids = HashMap::from([(found.id, new_found), (footage.id, new_footage)]);
        let copy = rights.copied(version, &ids);
        assert_eq!(copy.on_screen, [new_footage], "only what the version keeps");

        assert_eq!(copy.licences.len(), 1);
        let record = &copy.licences[0];
        assert_ne!(record.id, kept.id);
        assert_eq!((record.project, record.asset), (version, new_found));
        assert_eq!(record.checksum, kept.checksum);
        assert_eq!(
            copy.declarations,
            [Declaration {
                asset: new_footage,
                project: version,
                ..declaration
            }]
        );
        assert_eq!(
            copy.derived,
            [DerivedLink {
                project: version,
                file: "bridge-1.mp4".into(),
                record: record.id,
            }]
        );
    }
}
