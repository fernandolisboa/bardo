//! Bardo's licence catalog (#439, docs/spec/dossier.md *Licences*,
//! ADR-0056 point 5): every licence code Bardo knows, what each asks for
//! and allows, the conditions shown before publishing, and which are
//! offered, refused or unknown.
//!
//! A media bank's own licence values are mapped to these codes by its
//! adapter, or by a custom bank's description; a value no code matches is
//! **unknown** and never offered. NonCommercial and NoDerivatives licences
//! are known and **refused**: a monetized channel is commercial use, and
//! Bardo always crops, scales and grades. ShareAlike licences are offered
//! only with *Allow ShareAlike licences* on. Bardo never assumes fair use.

use std::fmt;
use std::str::FromStr;

/// A Creative Commons licence version Bardo knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CcVersion {
    V2_0,
    V2_5,
    V3_0,
    V4_0,
}

impl CcVersion {
    /// Newest first: the order a pick prefers among equal licences.
    pub const ALL: [CcVersion; 4] = [
        CcVersion::V4_0,
        CcVersion::V3_0,
        CcVersion::V2_5,
        CcVersion::V2_0,
    ];

    /// As a licence code and address write it: `4.0`.
    pub fn code(self) -> &'static str {
        match self {
            CcVersion::V2_0 => "2.0",
            CcVersion::V2_5 => "2.5",
            CcVersion::V3_0 => "3.0",
            CcVersion::V4_0 => "4.0",
        }
    }

    fn parse(text: &str) -> Option<CcVersion> {
        CcVersion::ALL
            .into_iter()
            .find(|version| version.code() == text)
    }
}

/// A licence Bardo can offer: the code a licence record keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LicenceCode {
    /// Marked public domain, no known copyright.
    PublicDomain,
    /// Creative Commons Zero, a waiver.
    Cc0,
    /// A work of the US federal government, with NASA's conditions.
    UsGov,
    /// Creative Commons Attribution.
    CcBy(CcVersion),
    /// Creative Commons Attribution-ShareAlike: offered only with *Allow
    /// ShareAlike licences* on.
    CcBySa(CcVersion),
    /// The Pexels licence.
    Pexels,
    /// The Pixabay content licence.
    Pixabay,
}

/// What a licence asks for its credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Attribution {
    /// Not required; Bardo credits every found asset anyway.
    CreditedAnyway,
    /// Required, with the licence's address and that the work was changed.
    Required,
}

/// What a licence asks for and allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LicenceTerms {
    pub attribution: Attribution,
    /// The work may be changed (cropped, scaled, graded, animated).
    pub changes: bool,
    /// The work may be used commercially (a monetized channel).
    pub commercial: bool,
    /// A changed work is shared under the same licence.
    pub share_alike: bool,
}

/// A condition of a licence, shown before publishing and kept in a
/// licence record as it was when the file was downloaded. Stored by its
/// code; its text is in the interface's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LicenceCondition {
    /// NASA's insignia or logotype is never used as branding, a thumbnail
    /// or cover art.
    NoAgencyInsignia,
    /// No endorsement is implied by the agency, people or brands shown.
    NoEndorsement,
    /// A current astronaut's name or likeness is never used to promote.
    NoAstronautPromotion,
    /// Never resold or redistributed unaltered.
    NotResoldUnaltered,
    /// An identifiable person is never shown in a way that offends.
    NoOffensivePortrayal,
    /// A picture showing a trademark, logo or brand is not used
    /// commercially.
    NoTrademarkCommercial,
    /// The changed work is shared under the same licence, and the whole
    /// video may have to be.
    ShareAlike,
    /// Whether placing the work in a video makes the video an adaptation
    /// is not settled; Bardo shows it rather than decides it.
    AdaptationUncertain,
    /// Creative Commons licences forbid technological measures that
    /// restrict what the licence allows; how that meets the networks' own
    /// copy protection is not settled.
    TechnologicalMeasures,
}

impl LicenceCondition {
    pub const ALL: [LicenceCondition; 9] = [
        LicenceCondition::NoAgencyInsignia,
        LicenceCondition::NoEndorsement,
        LicenceCondition::NoAstronautPromotion,
        LicenceCondition::NotResoldUnaltered,
        LicenceCondition::NoOffensivePortrayal,
        LicenceCondition::NoTrademarkCommercial,
        LicenceCondition::ShareAlike,
        LicenceCondition::AdaptationUncertain,
        LicenceCondition::TechnologicalMeasures,
    ];

    /// Stable name stored in a licence record.
    pub fn code(self) -> &'static str {
        match self {
            LicenceCondition::NoAgencyInsignia => "no-agency-insignia",
            LicenceCondition::NoEndorsement => "no-endorsement",
            LicenceCondition::NoAstronautPromotion => "no-astronaut-promotion",
            LicenceCondition::NotResoldUnaltered => "not-resold-unaltered",
            LicenceCondition::NoOffensivePortrayal => "no-offensive-portrayal",
            LicenceCondition::NoTrademarkCommercial => "no-trademark-commercial",
            LicenceCondition::ShareAlike => "share-alike",
            LicenceCondition::AdaptationUncertain => "adaptation-uncertain",
            LicenceCondition::TechnologicalMeasures => "technological-measures",
        }
    }

    pub fn from_code(code: &str) -> Option<LicenceCondition> {
        LicenceCondition::ALL
            .into_iter()
            .find(|condition| condition.code() == code)
    }
}

/// Why a known licence is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// NonCommercial: a monetized channel is commercial use.
    NonCommercial,
    /// NoDerivatives: Bardo always crops, scales and grades.
    NoDerivatives,
}

/// What a licence code reads as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LicenceReading {
    /// A licence Bardo can offer (ShareAlike ones only when allowed).
    Known(LicenceCode),
    /// A licence Bardo knows and never offers.
    Refused(Refusal),
    /// Nothing Bardo knows: never offered.
    Unknown,
}

/// Why a result's licences keep it out of the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeftOut {
    /// Every licence it states that Bardo knows is refused.
    Refused,
    /// Only a ShareAlike licence would do, and those are not allowed.
    ShareAlikeOff,
    /// No licence it states is one Bardo knows.
    Unknown,
}

impl LicenceCode {
    /// Every code, in the order a pick prefers: the one that asks least
    /// first.
    pub const ALL: [LicenceCode; 13] = [
        LicenceCode::Cc0,
        LicenceCode::PublicDomain,
        LicenceCode::UsGov,
        LicenceCode::Pexels,
        LicenceCode::Pixabay,
        LicenceCode::CcBy(CcVersion::V4_0),
        LicenceCode::CcBy(CcVersion::V3_0),
        LicenceCode::CcBy(CcVersion::V2_5),
        LicenceCode::CcBy(CcVersion::V2_0),
        LicenceCode::CcBySa(CcVersion::V4_0),
        LicenceCode::CcBySa(CcVersion::V3_0),
        LicenceCode::CcBySa(CcVersion::V2_5),
        LicenceCode::CcBySa(CcVersion::V2_0),
    ];

    /// Bardo's code, stored in a licence record and named in a bank
    /// description's map: `public-domain`, `cc0`, `us-gov`, `cc-by-4.0`,
    /// `cc-by-sa-3.0`, `pexels`, `pixabay`.
    pub fn code(self) -> String {
        match self {
            LicenceCode::PublicDomain => "public-domain".to_owned(),
            LicenceCode::Cc0 => "cc0".to_owned(),
            LicenceCode::UsGov => "us-gov".to_owned(),
            LicenceCode::CcBy(version) => format!("cc-by-{}", version.code()),
            LicenceCode::CcBySa(version) => format!("cc-by-sa-{}", version.code()),
            LicenceCode::Pexels => "pexels".to_owned(),
            LicenceCode::Pixabay => "pixabay".to_owned(),
        }
    }

    /// How much it asks, for a result under several licences: the lowest
    /// is taken. Waivers and public domain first, then the licences that
    /// ask no credit, then CC BY (newest version first), then ShareAlike.
    pub fn asks(self) -> u8 {
        let newest_first = |version: CcVersion| match version {
            CcVersion::V4_0 => 0,
            CcVersion::V3_0 => 1,
            CcVersion::V2_5 => 2,
            CcVersion::V2_0 => 3,
        };
        match self {
            LicenceCode::Cc0 => 0,
            LicenceCode::PublicDomain => 1,
            LicenceCode::UsGov => 2,
            LicenceCode::Pexels => 3,
            LicenceCode::Pixabay => 4,
            LicenceCode::CcBy(version) => 10 + newest_first(version),
            LicenceCode::CcBySa(version) => 20 + newest_first(version),
        }
    }

    /// What it asks for and allows.
    pub fn terms(self) -> LicenceTerms {
        let anyway = |share_alike| LicenceTerms {
            attribution: Attribution::CreditedAnyway,
            changes: true,
            commercial: true,
            share_alike,
        };
        match self {
            LicenceCode::PublicDomain
            | LicenceCode::Cc0
            | LicenceCode::UsGov
            | LicenceCode::Pexels
            | LicenceCode::Pixabay => anyway(false),
            LicenceCode::CcBy(_) => LicenceTerms {
                attribution: Attribution::Required,
                ..anyway(false)
            },
            LicenceCode::CcBySa(_) => LicenceTerms {
                attribution: Attribution::Required,
                ..anyway(true)
            },
        }
    }

    /// Its conditions, shown before publishing and kept in each record.
    pub fn conditions(self) -> Vec<LicenceCondition> {
        use LicenceCondition as C;
        match self {
            LicenceCode::PublicDomain | LicenceCode::Cc0 => Vec::new(),
            LicenceCode::UsGov => vec![
                C::NoAgencyInsignia,
                C::NoEndorsement,
                C::NoAstronautPromotion,
            ],
            LicenceCode::CcBy(_) => vec![C::AdaptationUncertain, C::TechnologicalMeasures],
            LicenceCode::CcBySa(_) => vec![
                C::ShareAlike,
                C::AdaptationUncertain,
                C::TechnologicalMeasures,
            ],
            LicenceCode::Pexels => vec![
                C::NotResoldUnaltered,
                C::NoEndorsement,
                C::NoOffensivePortrayal,
            ],
            LicenceCode::Pixabay => vec![
                C::NotResoldUnaltered,
                C::NoEndorsement,
                C::NoOffensivePortrayal,
                C::NoTrademarkCommercial,
            ],
        }
    }

    /// Whether it is offered: always, but ShareAlike ones only with
    /// *Allow ShareAlike licences* on.
    pub fn offered(self, allow_share_alike: bool) -> bool {
        !self.terms().share_alike || allow_share_alike
    }

    /// Whether a candidate under it may be approved only once the media
    /// review read it and warned of no logo or trademark: Pixabay's
    /// licence forbids commercial use of one.
    pub fn needs_review_to_approve(self) -> bool {
        self == LicenceCode::Pixabay
    }

    /// Its short name, the same in every language: `CC BY 4.0`. Public
    /// domain, US government works and the banks' own licences have
    /// names in the interface's language instead (`None`).
    pub fn short_name(self) -> Option<String> {
        match self {
            LicenceCode::Cc0 => Some("CC0 1.0".to_owned()),
            LicenceCode::CcBy(version) => Some(format!("CC BY {}", version.code())),
            LicenceCode::CcBySa(version) => Some(format!("CC BY-SA {}", version.code())),
            LicenceCode::PublicDomain
            | LicenceCode::UsGov
            | LicenceCode::Pexels
            | LicenceCode::Pixabay => None,
        }
    }

    /// The page that states it, for a credit line. `us-gov` points at
    /// NASA's media guidelines: NASA is the only US government bank Bardo
    /// knows; another would need its own page.
    pub fn address(self) -> String {
        match self {
            LicenceCode::PublicDomain => {
                "https://creativecommons.org/publicdomain/mark/1.0/".to_owned()
            }
            LicenceCode::Cc0 => "https://creativecommons.org/publicdomain/zero/1.0/".to_owned(),
            LicenceCode::UsGov => {
                "https://www.nasa.gov/nasa-brand-center/images-and-media/".to_owned()
            }
            LicenceCode::CcBy(version) => {
                format!(
                    "https://creativecommons.org/licenses/by/{}/",
                    version.code()
                )
            }
            LicenceCode::CcBySa(version) => {
                format!(
                    "https://creativecommons.org/licenses/by-sa/{}/",
                    version.code()
                )
            }
            LicenceCode::Pexels => "https://www.pexels.com/license/".to_owned(),
            LicenceCode::Pixabay => "https://pixabay.com/service/license-summary/".to_owned(),
        }
    }

    /// The licences listed in Settings › Dossier, in the order a pick
    /// prefers.
    pub fn catalog() -> Vec<LicenceCode> {
        LicenceCode::ALL.to_vec()
    }
}

impl fmt::Display for LicenceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a licence Bardo offers: {0}")]
pub struct NotOffered(pub String);

impl FromStr for LicenceCode {
    type Err = NotOffered;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match read_licence(s) {
            LicenceReading::Known(code) => Ok(code),
            LicenceReading::Refused(_) | LicenceReading::Unknown => Err(NotOffered(s.to_owned())),
        }
    }
}

/// What Bardo's licence code `code` reads as: exact codes only, as a
/// record or a bank description writes them. Every NonCommercial and
/// NoDerivatives Creative Commons code (`cc-by-nc-4.0`, `cc-by-nd-3.0`,
/// `cc-by-nc-sa-2.0`, `cc-by-nc-nd-2.5`) is refused; anything else no code
/// matches is unknown.
pub fn read_licence(code: &str) -> LicenceReading {
    if let Some(known) = LicenceCode::catalog()
        .into_iter()
        .find(|known| known.code() == code)
    {
        return LicenceReading::Known(known);
    }
    let refused = [
        ("cc-by-nc-sa-", Refusal::NonCommercial),
        ("cc-by-nc-nd-", Refusal::NonCommercial),
        ("cc-by-nc-", Refusal::NonCommercial),
        ("cc-by-nd-", Refusal::NoDerivatives),
    ];
    for (prefix, why) in refused {
        if let Some(version) = code.strip_prefix(prefix)
            && CcVersion::parse(version).is_some()
        {
            return LicenceReading::Refused(why);
        }
    }
    LicenceReading::Unknown
}

/// The licence a result stated under `readings` is offered under: the
/// offered one that asks least. A result Bardo cannot offer says why, the
/// most telling reason first: a ShareAlike licence it may not use, then a
/// refused licence, then nothing known.
pub fn pick_licence(
    readings: &[LicenceReading],
    allow_share_alike: bool,
) -> Result<LicenceCode, LeftOut> {
    let known = readings.iter().filter_map(|reading| match reading {
        LicenceReading::Known(code) => Some(*code),
        LicenceReading::Refused(_) | LicenceReading::Unknown => None,
    });
    if let Some(code) = known
        .clone()
        .filter(|code| code.offered(allow_share_alike))
        .min_by_key(|code| code.asks())
    {
        return Ok(code);
    }
    if known.clone().next().is_some() {
        return Err(LeftOut::ShareAlikeOff);
    }
    if readings
        .iter()
        .any(|reading| matches!(reading, LicenceReading::Refused(_)))
    {
        return Err(LeftOut::Refused);
    }
    Err(LeftOut::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offered_code_reads_back_as_itself() {
        for code in LicenceCode::catalog() {
            assert_eq!(read_licence(&code.code()), LicenceReading::Known(code));
            assert_eq!(code.code().parse::<LicenceCode>(), Ok(code));
        }
        assert_eq!(LicenceCode::catalog().len(), 13);
        assert_eq!(LicenceCode::CcBySa(CcVersion::V2_5).code(), "cc-by-sa-2.5");
        assert_eq!(LicenceCode::CcBy(CcVersion::V4_0).code(), "cc-by-4.0");
    }

    #[test]
    fn noncommercial_and_noderivatives_licences_are_known_and_refused() {
        for version in ["2.0", "2.5", "3.0", "4.0"] {
            assert_eq!(
                read_licence(&format!("cc-by-nc-{version}")),
                LicenceReading::Refused(Refusal::NonCommercial)
            );
            assert_eq!(
                read_licence(&format!("cc-by-nc-sa-{version}")),
                LicenceReading::Refused(Refusal::NonCommercial)
            );
            assert_eq!(
                read_licence(&format!("cc-by-nc-nd-{version}")),
                LicenceReading::Refused(Refusal::NonCommercial)
            );
            assert_eq!(
                read_licence(&format!("cc-by-nd-{version}")),
                LicenceReading::Refused(Refusal::NoDerivatives)
            );
        }
        assert!("cc-by-nc-4.0".parse::<LicenceCode>().is_err());
    }

    #[test]
    fn anything_else_is_unknown() {
        for value in [
            "",
            "CC-BY-4.0",
            "cc-by-1.0",
            "cc-by-4.0 ",
            "cc-by-nc-5.0",
            "fair-use",
            "gfdl",
            "all-rights-reserved",
            "https://creativecommons.org/licenses/by/4.0/",
        ] {
            assert_eq!(read_licence(value), LicenceReading::Unknown, "{value:?}");
        }
    }

    #[test]
    fn the_table_says_what_each_licence_asks_for_and_allows() {
        for code in LicenceCode::catalog() {
            let terms = code.terms();
            assert!(terms.changes && terms.commercial, "{code}");
            let cc = matches!(code, LicenceCode::CcBy(_) | LicenceCode::CcBySa(_));
            assert_eq!(terms.attribution == Attribution::Required, cc, "{code}");
            assert_eq!(
                terms.share_alike,
                matches!(code, LicenceCode::CcBySa(_)),
                "{code}"
            );
            assert!(code.address().starts_with("https://"), "{code}");
        }
        assert_eq!(
            LicenceCode::CcBy(CcVersion::V3_0).address(),
            "https://creativecommons.org/licenses/by/3.0/"
        );
        assert_eq!(
            LicenceCode::CcBySa(CcVersion::V4_0).short_name().as_deref(),
            Some("CC BY-SA 4.0")
        );
        assert!(LicenceCode::Pexels.short_name().is_none());
    }

    #[test]
    fn conditions_follow_the_licence() {
        use LicenceCondition as C;
        assert!(LicenceCode::Cc0.conditions().is_empty());
        assert!(
            LicenceCode::UsGov
                .conditions()
                .contains(&C::NoAstronautPromotion)
        );
        assert!(
            LicenceCode::Pixabay
                .conditions()
                .contains(&C::NoTrademarkCommercial)
        );
        assert!(
            !LicenceCode::Pexels
                .conditions()
                .contains(&C::NoTrademarkCommercial)
        );
        assert!(
            LicenceCode::CcBySa(CcVersion::V2_0)
                .conditions()
                .contains(&C::ShareAlike)
        );
        assert!(
            !LicenceCode::CcBy(CcVersion::V4_0)
                .conditions()
                .contains(&C::ShareAlike)
        );
        for condition in C::ALL {
            assert_eq!(C::from_code(condition.code()), Some(condition));
        }
        assert_eq!(C::from_code("fair-use"), None);
    }

    #[test]
    fn sharealike_is_offered_only_when_allowed() {
        let sa = LicenceCode::CcBySa(CcVersion::V4_0);
        assert!(!sa.offered(false));
        assert!(sa.offered(true));
        for code in LicenceCode::catalog() {
            assert!(code.offered(true));
            assert_eq!(code.offered(false), !code.terms().share_alike);
        }
        assert!(LicenceCode::Pixabay.needs_review_to_approve());
        assert!(!LicenceCode::Pexels.needs_review_to_approve());
    }

    #[test]
    fn a_result_under_several_licences_takes_the_offered_one_that_asks_least() {
        let by = LicenceReading::Known(LicenceCode::CcBy(CcVersion::V3_0));
        let by4 = LicenceReading::Known(LicenceCode::CcBy(CcVersion::V4_0));
        let sa = LicenceReading::Known(LicenceCode::CcBySa(CcVersion::V4_0));
        let cc0 = LicenceReading::Known(LicenceCode::Cc0);
        let nc = read_licence("cc-by-nc-4.0");
        let unknown = LicenceReading::Unknown;

        assert_eq!(
            pick_licence(&[sa, by], false),
            Ok(LicenceCode::CcBy(CcVersion::V3_0))
        );
        assert_eq!(
            pick_licence(&[by, by4], false),
            Ok(LicenceCode::CcBy(CcVersion::V4_0))
        );
        assert_eq!(pick_licence(&[sa, by, cc0], true), Ok(LicenceCode::Cc0));
        assert_eq!(
            pick_licence(&[nc, by], false),
            Ok(LicenceCode::CcBy(CcVersion::V3_0))
        );
        assert_eq!(
            pick_licence(&[sa], true),
            Ok(LicenceCode::CcBySa(CcVersion::V4_0))
        );
        assert_eq!(pick_licence(&[sa, nc], false), Err(LeftOut::ShareAlikeOff));
        assert_eq!(pick_licence(&[nc, unknown], false), Err(LeftOut::Refused));
        assert_eq!(pick_licence(&[unknown], true), Err(LeftOut::Unknown));
        assert_eq!(pick_licence(&[], true), Err(LeftOut::Unknown));
    }
}
