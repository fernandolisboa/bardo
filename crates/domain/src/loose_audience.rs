//! Loose audiences (#412, ADR-0064): who a loose ad of a global product
//! speaks to, described by the user, since a loose ad has no channel whose
//! audience the angles could be written for. A product may keep several
//! (students in the United States, students in Brazil); each keeps its
//! own angles.

use std::time::SystemTime;

use crate::{
    ChannelDraft, ChannelId, ContentLanguage, Country, Niche, PersonaId, ProductId, ProfileId,
    VideoSettings,
};

uuid_id!(
    /// Identifies a loose audience.
    LooseAudienceId
);

/// Why a typed loose audience is not valid. One entry per problem, so a
/// form can show them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LooseAudienceFieldError {
    NameRequired,
    NameTooLong,
    /// Another audience of the product has the name, whatever the case.
    NameTaken,
    WhoRequired,
    WhoTooLong,
}

impl LooseAudienceFieldError {
    pub const ALL: [LooseAudienceFieldError; 5] = [
        LooseAudienceFieldError::NameRequired,
        LooseAudienceFieldError::NameTooLong,
        LooseAudienceFieldError::NameTaken,
        LooseAudienceFieldError::WhoRequired,
        LooseAudienceFieldError::WhoTooLong,
    ];
}

/// A loose audience as the user types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LooseAudienceDraft {
    pub name: String,
    /// Who they are; starts as the product's *Who it is for*.
    pub who: String,
    pub language: ContentLanguage,
    pub country: Country,
    /// A global narrator; `None` follows the video's settings.
    pub narrator: Option<PersonaId>,
}

impl LooseAudienceDraft {
    /// A new audience's form: the product's *Who it is for*, and the
    /// language and country a new channel starts with.
    /// A product's *Who it is for* may be longer than an audience's
    /// *Who they are*: it is cut to fit, so the first save goes through.
    pub fn starting(who: &str) -> Self {
        let defaults = ChannelDraft::default();
        Self {
            name: String::new(),
            who: who
                .trim()
                .chars()
                .take(LooseAudience::MAX_WHO_CHARS)
                .collect::<String>()
                .trim_end()
                .to_owned(),
            language: defaults.language,
            country: defaults.country,
            narrator: None,
        }
    }
}

/// Who a loose ad of a product speaks to. It references no channel: the
/// channel whose settings a loose ad starts from is asked when an angle is
/// approved, so no global record points into a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LooseAudience {
    pub id: LooseAudienceId,
    pub owner: ProfileId,
    pub product: ProductId,
    name: String,
    who: String,
    pub language: ContentLanguage,
    pub country: Country,
    /// A global narrator; `None` follows the video's settings.
    pub narrator: Option<PersonaId>,
    pub created_at: SystemTime,
}

/// Every stored field of a loose audience, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LooseAudienceRecord {
    pub id: LooseAudienceId,
    pub owner: ProfileId,
    pub product: ProductId,
    pub name: String,
    pub who: String,
    pub language: ContentLanguage,
    pub country: Country,
    pub narrator: Option<PersonaId>,
    pub created_at: SystemTime,
}

/// The draft's name and who they are, trimmed and checked.
fn checked(draft: &LooseAudienceDraft) -> Result<(String, String), Vec<LooseAudienceFieldError>> {
    let mut errors = Vec::new();
    let name = draft.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        errors.push(LooseAudienceFieldError::NameRequired);
    } else if name.chars().count() > LooseAudience::MAX_NAME_CHARS {
        errors.push(LooseAudienceFieldError::NameTooLong);
    }
    let who = draft.who.trim().to_owned();
    if who.is_empty() {
        errors.push(LooseAudienceFieldError::WhoRequired);
    } else if who.chars().count() > LooseAudience::MAX_WHO_CHARS {
        errors.push(LooseAudienceFieldError::WhoTooLong);
    }
    if errors.is_empty() {
        Ok((name, who))
    } else {
        Err(errors)
    }
}

impl LooseAudience {
    /// Limits are in characters, not bytes, so accents count once.
    pub const MAX_NAME_CHARS: usize = 60;
    pub const MAX_WHO_CHARS: usize = 500;

    /// A new audience of `product`, from what the user typed.
    pub fn new(
        owner: ProfileId,
        product: ProductId,
        draft: &LooseAudienceDraft,
        now: SystemTime,
    ) -> Result<Self, Vec<LooseAudienceFieldError>> {
        let (name, who) = checked(draft)?;
        Ok(Self {
            id: LooseAudienceId::new(),
            owner,
            product,
            name,
            who,
            language: draft.language,
            country: draft.country,
            narrator: draft.narrator,
            created_at: now,
        })
    }

    pub fn restore(record: LooseAudienceRecord) -> Self {
        Self {
            id: record.id,
            owner: record.owner,
            product: record.product,
            name: record.name,
            who: record.who,
            language: record.language,
            country: record.country,
            narrator: record.narrator,
            created_at: record.created_at,
        }
    }

    /// Replaces what the user typed. Angles already proposed keep their
    /// words; the next proposal reads the new description.
    pub fn edit(&mut self, draft: &LooseAudienceDraft) -> Result<(), Vec<LooseAudienceFieldError>> {
        let (name, who) = checked(draft)?;
        self.name = name;
        self.who = who;
        self.language = draft.language;
        self.country = draft.country;
        self.narrator = draft.narrator;
        Ok(())
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Who they are, as the user described them.
    pub fn who(&self) -> &str {
        &self.who
    }

    /// The draft that changes nothing.
    pub fn draft(&self) -> LooseAudienceDraft {
        LooseAudienceDraft {
            name: self.name.clone(),
            who: self.who.clone(),
            language: self.language,
            country: self.country,
            narrator: self.narrator,
        }
    }

    /// Whether `other` would read as the same name, whatever the case.
    pub fn same_name(&self, other: &str) -> bool {
        let other = other.split_whitespace().collect::<Vec<_>>().join(" ");
        self.name.to_lowercase() == other.to_lowercase()
    }

    /// A loose ad's settings for this audience: `settings` as *New loose
    /// video* starts them, then the audience's language and country, its
    /// narrator when it names one, and the video's niche.
    pub fn settle(&self, settings: VideoSettings, niche: &Niche) -> VideoSettings {
        let mut draft = ChannelDraft::from(&settings.details);
        draft.language = self.language;
        draft.country = self.country;
        if let Some(narrator) = self.narrator {
            draft.default_persona = Some(narrator);
        }
        draft.niche = niche.label().to_owned();
        match crate::ChannelDetails::validate(draft) {
            Ok(details) => VideoSettings {
                angle: settings.angle,
                details,
            },
            // Every field came from valid settings; the niche is a valid
            // one too. Keep what was there rather than lose the video.
            Err(_) => settings,
        }
    }
}

/// What an ad angle is written for: one channel's audience, or one loose
/// audience of its product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AngleTarget {
    Channel(ChannelId),
    Audience(LooseAudienceId),
}

impl AngleTarget {
    pub fn channel(self) -> Option<ChannelId> {
        match self {
            AngleTarget::Channel(channel) => Some(channel),
            AngleTarget::Audience(_) => None,
        }
    }

    pub fn audience(self) -> Option<LooseAudienceId> {
        match self {
            AngleTarget::Channel(_) => None,
            AngleTarget::Audience(audience) => Some(audience),
        }
    }

    /// The target's id as text, as a job's work names it: channels and
    /// audiences have ids of their own, so one never reads as the other.
    pub fn key(self) -> String {
        match self {
            AngleTarget::Channel(channel) => channel.to_string(),
            AngleTarget::Audience(audience) => audience.to_string(),
        }
    }
}

impl From<ChannelId> for AngleTarget {
    fn from(channel: ChannelId) -> Self {
        AngleTarget::Channel(channel)
    }
}

impl From<LooseAudienceId> for AngleTarget {
    fn from(audience: LooseAudienceId) -> Self {
        AngleTarget::Audience(audience)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{ChannelDetails, ThemeIdea};

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn draft(name: &str, who: &str) -> LooseAudienceDraft {
        LooseAudienceDraft {
            name: name.into(),
            who: who.into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            narrator: None,
        }
    }

    #[test]
    fn an_audience_is_trimmed_and_needs_a_name_and_who_they_are() {
        let audience = LooseAudience::new(
            ProfileId::new(),
            ProductId::new(),
            &draft("  Students \n in Brazil ", "  People who write by hand. "),
            at(1),
        )
        .unwrap();
        assert_eq!(audience.name(), "Students in Brazil");
        assert_eq!(audience.who(), "People who write by hand.");
        assert_eq!(audience.language, ContentLanguage::Portuguese);

        assert_eq!(
            LooseAudience::new(ProfileId::new(), ProductId::new(), &draft(" ", "\n"), at(1)),
            Err(vec![
                LooseAudienceFieldError::NameRequired,
                LooseAudienceFieldError::WhoRequired
            ])
        );
    }

    #[test]
    fn limits_count_characters_and_report_every_problem() {
        let fits = draft(
            &"é".repeat(LooseAudience::MAX_NAME_CHARS),
            &"é".repeat(LooseAudience::MAX_WHO_CHARS),
        );
        assert!(LooseAudience::new(ProfileId::new(), ProductId::new(), &fits, at(1)).is_ok());
        let long = draft(
            &"a".repeat(LooseAudience::MAX_NAME_CHARS + 1),
            &"a".repeat(LooseAudience::MAX_WHO_CHARS + 1),
        );
        assert_eq!(
            LooseAudience::new(ProfileId::new(), ProductId::new(), &long, at(1)),
            Err(vec![
                LooseAudienceFieldError::NameTooLong,
                LooseAudienceFieldError::WhoTooLong
            ])
        );
    }

    #[test]
    fn editing_replaces_every_field_or_nothing() {
        let mut audience =
            LooseAudience::new(ProfileId::new(), ProductId::new(), &draft("A", "B"), at(1))
                .unwrap();
        let narrator = PersonaId::new();
        let mut changed = draft("Students in the US", "Night owls");
        changed.language = ContentLanguage::English;
        changed.country = Country::UnitedStates;
        changed.narrator = Some(narrator);
        audience.edit(&changed).unwrap();
        assert_eq!(audience.draft(), changed);

        assert!(audience.edit(&draft("", "x")).is_err());
        assert_eq!(audience.name(), "Students in the US");
    }

    #[test]
    fn names_match_whatever_the_case() {
        let audience = LooseAudience::new(
            ProfileId::new(),
            ProductId::new(),
            &draft("Estudantes", "B"),
            at(1),
        )
        .unwrap();
        assert!(audience.same_name("  ESTUDANTES "));
        assert!(!audience.same_name("Estudante"));
    }

    #[test]
    fn a_new_audience_starts_from_the_product_and_a_new_channel() {
        let defaults = ChannelDraft::default();
        let starting = LooseAudienceDraft::starting("  Students who write by hand ");
        assert_eq!(starting.who, "Students who write by hand");
        assert_eq!(starting.language, defaults.language);
        assert_eq!(starting.country, defaults.country);
        assert_eq!(starting.narrator, None);
        assert!(starting.name.is_empty());
        // A longer Who it is for is cut to fit.
        let long = LooseAudienceDraft::starting(&"ab ".repeat(400));
        assert!(long.who.chars().count() <= LooseAudience::MAX_WHO_CHARS);
        assert!(!long.who.ends_with(' '));
    }

    #[test]
    fn settling_gives_the_settings_the_audience_and_the_niche() {
        let idea = ThemeIdea::new("Never buy another notebook", "Refills.").unwrap();
        let channel = ChannelDetails::validate(ChannelDraft {
            name: "Study Desk".into(),
            niche: "study tips".into(),
            language: ContentLanguage::English,
            country: Country::UnitedStates,
            default_persona: Some(PersonaId::new()),
            ..ChannelDraft::default()
        })
        .unwrap();
        let started = VideoSettings::starting(&idea, Some(&channel), |_| true);
        let niche = Niche::new("Stationery").unwrap();

        let mut audience =
            LooseAudience::new(ProfileId::new(), ProductId::new(), &draft("BR", "W"), at(1))
                .unwrap();
        // No narrator of its own: the settings' stays.
        let settled = audience.settle(started.clone(), &niche);
        assert_eq!(settled.details.language(), ContentLanguage::Portuguese);
        assert_eq!(settled.details.country(), Country::Brazil);
        assert_eq!(settled.details.niche(), "Stationery");
        assert_eq!(settled.details.default_persona(), channel.default_persona());
        assert_eq!(settled.details.name(), "Never buy another notebook");
        assert_eq!(settled.angle, "Refills.");

        let narrator = PersonaId::new();
        audience.narrator = Some(narrator);
        let settled = audience.settle(started, &niche);
        assert_eq!(settled.details.default_persona(), Some(narrator));
    }

    #[test]
    fn a_target_is_a_channel_or_an_audience() {
        let channel = ChannelId::new();
        let audience = LooseAudienceId::new();
        assert_eq!(AngleTarget::Channel(channel).channel(), Some(channel));
        assert_eq!(AngleTarget::Channel(channel).audience(), None);
        assert_eq!(AngleTarget::Audience(audience).audience(), Some(audience));
        assert_eq!(AngleTarget::Audience(audience).channel(), None);
        assert_eq!(AngleTarget::Audience(audience).key(), audience.to_string());
    }
}
