//! The audience a channel targets: content language and country.
//!
//! Both are closed lists so every value has a translated name in the UI and
//! maps onto what the YouTube Data API accepts (`relevanceLanguage` takes
//! ISO 639-1, `regionCode` takes ISO 3166-1 alpha-2). Adding a market is
//! adding a variant here and its name to the locale files.

use std::fmt;
use std::str::FromStr;

/// Language a channel's videos are made in (ISO 639-1). Independent of the
/// app's own interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ContentLanguage {
    #[default]
    English,
    Portuguese,
    Spanish,
    German,
    French,
}

impl ContentLanguage {
    pub const ALL: [ContentLanguage; 5] = [
        ContentLanguage::English,
        ContentLanguage::Portuguese,
        ContentLanguage::Spanish,
        ContentLanguage::German,
        ContentLanguage::French,
    ];

    /// ISO 639-1 code, lowercase.
    pub fn code(self) -> &'static str {
        match self {
            ContentLanguage::English => "en",
            ContentLanguage::Portuguese => "pt",
            ContentLanguage::Spanish => "es",
            ContentLanguage::German => "de",
            ContentLanguage::French => "fr",
        }
    }
}

impl fmt::Display for ContentLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// The little words each language is told by, those it shares with another
/// left out.
const TOLD_BY: [(ContentLanguage, &[&str]); 5] = [
    (
        ContentLanguage::English,
        &[
            "the", "and", "of", "is", "it", "that", "you", "was", "with", "this", "they", "are",
        ],
    ),
    (
        ContentLanguage::Portuguese,
        &[
            "não", "uma", "você", "isso", "em", "ele", "ela", "mas", "é", "eu", "foi", "do",
        ],
    ),
    (
        ContentLanguage::Spanish,
        &[
            "el", "los", "las", "y", "una", "pero", "es", "en", "yo", "del", "muy", "eso",
        ],
    ),
    (
        ContentLanguage::German,
        &[
            "der", "und", "ist", "nicht", "das", "ich", "ein", "eine", "wir", "mit", "auf", "sie",
        ],
    ),
    (
        ContentLanguage::French,
        &[
            "le", "et", "est", "je", "les", "des", "une", "pas", "vous", "il", "dans", "pour",
        ],
    ),
];
/// How many of them it takes to say.
const TOLD_FROM: usize = 5;

impl ContentLanguage {
    /// The language of what is said in `text`, as far as its little words
    /// tell; `None` when they do not, or two languages come close.
    pub fn told_from(text: &str) -> Option<Self> {
        let mut found = TOLD_BY.map(|(language, _)| (0, language));
        for word in text.split(|c: char| !c.is_alphabetic()) {
            let word = word.to_lowercase();
            for ((count, _), (_, told)) in found.iter_mut().zip(TOLD_BY) {
                *count += usize::from(told.contains(&word.as_str()));
            }
        }
        found.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
        let [(first, language), (second, _), ..] = found;
        (first >= TOLD_FROM && first >= second * 2).then_some(language)
    }

    /// The language to offer what is said in `text` in, for a channel of
    /// this one: the channel's, unless that is what is spoken already.
    pub fn to_offer(self, text: &str) -> Self {
        if Self::told_from(text) != Some(self) {
            self
        } else if self == ContentLanguage::English {
            ContentLanguage::Portuguese
        } else {
            ContentLanguage::English
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unsupported content language: {0}")]
pub struct UnsupportedContentLanguage(pub String);

impl FromStr for ContentLanguage {
    type Err = UnsupportedContentLanguage;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ContentLanguage::ALL
            .into_iter()
            .find(|language| language.code().eq_ignore_ascii_case(s))
            .ok_or_else(|| UnsupportedContentLanguage(s.to_owned()))
    }
}

/// Country a channel targets (ISO 3166-1 alpha-2). The list starts with the
/// launch markets (US, then BR) and other high-CPM markets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Country {
    #[default]
    UnitedStates,
    Brazil,
    Canada,
    UnitedKingdom,
    Australia,
    NewZealand,
    Ireland,
    Germany,
    France,
    Spain,
    Mexico,
    Portugal,
}

impl Country {
    pub const ALL: [Country; 12] = [
        Country::UnitedStates,
        Country::Brazil,
        Country::Canada,
        Country::UnitedKingdom,
        Country::Australia,
        Country::NewZealand,
        Country::Ireland,
        Country::Germany,
        Country::France,
        Country::Spain,
        Country::Mexico,
        Country::Portugal,
    ];

    /// ISO 3166-1 alpha-2 code, uppercase.
    pub fn code(self) -> &'static str {
        match self {
            Country::UnitedStates => "US",
            Country::Brazil => "BR",
            Country::Canada => "CA",
            Country::UnitedKingdom => "GB",
            Country::Australia => "AU",
            Country::NewZealand => "NZ",
            Country::Ireland => "IE",
            Country::Germany => "DE",
            Country::France => "FR",
            Country::Spain => "ES",
            Country::Mexico => "MX",
            Country::Portugal => "PT",
        }
    }
}

impl fmt::Display for Country {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unsupported country: {0}")]
pub struct UnsupportedCountry(pub String);

impl FromStr for Country {
    type Err = UnsupportedCountry;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Country::ALL
            .into_iter()
            .find(|country| country.code().eq_ignore_ascii_case(s))
            .ok_or_else(|| UnsupportedCountry(s.to_owned()))
    }
}

/// Where a channel's videos are aimed: the country and the content language.
/// Market data is fetched and cached per market.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Market {
    pub country: Country,
    pub language: ContentLanguage,
}

impl Market {
    pub fn new(country: Country, language: ContentLanguage) -> Self {
        Self { country, language }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn language_codes_round_trip() {
        for language in ContentLanguage::ALL {
            assert_eq!(language.code().parse(), Ok(language));
        }
    }

    #[test]
    fn language_codes_are_iso_639_1() {
        for language in ContentLanguage::ALL {
            let code = language.code();
            assert!(
                code.len() == 2 && code.chars().all(|c| c.is_ascii_lowercase()),
                "{code}"
            );
        }
    }

    #[test]
    fn unknown_language_code_is_rejected() {
        assert_eq!(
            "xx".parse::<ContentLanguage>(),
            Err(UnsupportedContentLanguage("xx".into()))
        );
        assert!("en-US".parse::<ContentLanguage>().is_err());
    }

    #[test]
    fn country_codes_round_trip_ignoring_case() {
        for country in Country::ALL {
            assert_eq!(country.code().parse(), Ok(country));
            assert_eq!(country.code().to_lowercase().parse(), Ok(country));
        }
    }

    #[test]
    fn country_codes_are_iso_3166_alpha_2() {
        for country in Country::ALL {
            let code = country.code();
            assert!(
                code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase()),
                "{code}"
            );
        }
    }

    #[test]
    fn unknown_country_code_is_rejected() {
        assert_eq!(
            "ZZ".parse::<Country>(),
            Err(UnsupportedCountry("ZZ".into()))
        );
        assert!("USA".parse::<Country>().is_err());
    }

    #[test]
    fn codes_are_unique() {
        let languages: HashSet<_> = ContentLanguage::ALL.map(ContentLanguage::code).into();
        assert_eq!(languages.len(), ContentLanguage::ALL.len());
        let countries: HashSet<_> = Country::ALL.map(Country::code).into();
        assert_eq!(countries.len(), Country::ALL.len());
    }

    #[test]
    fn defaults_are_the_first_launch_market() {
        assert_eq!(ContentLanguage::default(), ContentLanguage::English);
        assert_eq!(Country::default(), Country::UnitedStates);
    }

    #[test]
    fn a_language_is_told_by_its_little_words() {
        for (text, language) in [
            (
                "In November it started to send the same pattern again, and it was talking, \
                 but that made no sense to the people who were there with it",
                ContentLanguage::English,
            ),
            (
                "Eu não sei se você viu, mas ela foi embora e isso foi uma pena, não é",
                ContentLanguage::Portuguese,
            ),
            (
                "Yo creo que el problema es muy grande, pero los datos del sur no y una vez más",
                ContentLanguage::Spanish,
            ),
            (
                "Das ist nicht der Punkt, und ich glaube, wir haben eine Antwort mit dem Bild",
                ContentLanguage::German,
            ),
            (
                "Je pense que les gens et vous, dans une ville, il est tard, pas pour des amis",
                ContentLanguage::French,
            ),
        ] {
            assert_eq!(ContentLanguage::told_from(text), Some(language), "{text}");
        }
        assert_eq!(ContentLanguage::told_from("the and of"), None);
        assert_eq!(ContentLanguage::told_from(""), None);
    }

    #[test]
    fn what_is_said_is_offered_in_another_language() {
        let english = "it was the end of it and that is what you and the others are here for";
        let offered = |channel: ContentLanguage| channel.to_offer(english);
        assert_eq!(offered(ContentLanguage::French), ContentLanguage::French);
        assert_eq!(
            offered(ContentLanguage::English),
            ContentLanguage::Portuguese
        );
        assert_eq!(
            ContentLanguage::Spanish.to_offer(""),
            ContentLanguage::Spanish
        );
    }
}
