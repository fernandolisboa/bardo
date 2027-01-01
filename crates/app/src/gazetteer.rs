//! The places a relief map may be drawn around (#735,
//! docs/spec/3d-scenes.md § *Relief map*): the towns, rivers, mountains and
//! seas of Natural Earth, in the public domain, with their English and
//! Portuguese names, shipped with Bardo (`data/places`). What the user types
//! is looked up here and nowhere else, and so is the place a plan names: a
//! model never gives coordinates.

use std::sync::OnceLock;

use bardo_domain::{GeoPoint, MAP_LIMITS, MapCentre, UiLanguage};

use crate::guide::fold;

static LIST: &str = include_str!("../data/places/places.tsv");

/// What a place is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceKind {
    Country,
    Town,
    River,
    Lake,
    Sea,
    Mountain,
    Mountains,
    Island,
    Islands,
    Cape,
    Coast,
    Desert,
    Plateau,
    Plain,
    Peninsula,
    Isthmus,
    Region,
    Basin,
    Delta,
    Valley,
    Waterfall,
}

impl PlaceKind {
    fn read(code: &str) -> Option<Self> {
        Some(match code {
            "country" => Self::Country,
            "town" => Self::Town,
            "river" => Self::River,
            "lake" => Self::Lake,
            "sea" => Self::Sea,
            "mountain" => Self::Mountain,
            "mountains" => Self::Mountains,
            "island" => Self::Island,
            "islands" => Self::Islands,
            "cape" => Self::Cape,
            "coast" => Self::Coast,
            "desert" => Self::Desert,
            "plateau" => Self::Plateau,
            "plain" => Self::Plain,
            "peninsula" => Self::Peninsula,
            "isthmus" => Self::Isthmus,
            "region" => Self::Region,
            "basin" => Self::Basin,
            "delta" => Self::Delta,
            "valley" => Self::Valley,
            "waterfall" => Self::Waterfall,
            _ => return None,
        })
    }

    /// The width a map of it starts at, in km.
    pub fn starting_width(self) -> u32 {
        match self {
            Self::Town | Self::Waterfall | Self::Cape | Self::Isthmus => 40,
            Self::Mountain => 30,
            Self::Valley | Self::Delta | Self::Lake | Self::Island => 120,
            Self::Islands | Self::Peninsula | Self::Coast | Self::Basin => 400,
            Self::River | Self::Plateau | Self::Plain | Self::Region => 600,
            Self::Mountains | Self::Desert => 800,
            Self::Country => 1_000,
            Self::Sea => 1_500,
        }
    }
}

/// A place of the list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub kind: PlaceKind,
    /// How well known it is: 0 is the best.
    rank: u8,
    /// The country it is in, by its two letters; empty for what is in none
    /// or in many.
    country: &'static str,
    pub at: GeoPoint,
    english: &'static str,
    portuguese: &'static str,
    /// Another name it goes by; empty with none.
    own: &'static str,
}

impl Place {
    pub fn name(&self, language: UiLanguage) -> &'static str {
        match language {
            UiLanguage::PtBr => self.portuguese,
            UiLanguage::EnUs => self.english,
        }
    }

    /// The name of its country; empty for what is in none or in many, and
    /// for a country itself.
    pub fn country(&self, language: UiLanguage) -> &'static str {
        if self.kind == PlaceKind::Country {
            return "";
        }
        (list().countries.iter())
            .find(|(code, ..)| *code == self.country)
            .map_or("", |(_, english, portuguese)| match language {
                UiLanguage::PtBr => portuguese,
                UiLanguage::EnUs => english,
            })
    }

    /// What a map drawn around it is centred on.
    pub fn centre(&self, language: UiLanguage) -> MapCentre {
        MapCentre {
            name: Some(self.name(language).to_owned()),
            at: self.at,
        }
    }

    fn names(&self) -> impl Iterator<Item = &'static str> {
        [self.english, self.portuguese, self.own]
            .into_iter()
            .filter(|name| !name.is_empty())
    }
}

struct List {
    places: Vec<Place>,
    /// Each place's names as they are compared.
    folded: Vec<Vec<String>>,
    countries: Vec<(&'static str, &'static str, &'static str)>,
}

/// A text as it is compared: no capital, no accent, no sign.
fn plain(text: &str) -> String {
    let folded: String = fold(text).into_iter().collect();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn list() -> &'static List {
    static READ: OnceLock<List> = OnceLock::new();
    READ.get_or_init(|| {
        let (mut places, mut countries) = (Vec::new(), Vec::new());
        for line in LIST.lines() {
            let parts: Vec<&'static str> = line.split('\t').collect();
            match parts[..] {
                ["=", code, english, portuguese, ..] => {
                    countries.push((code, english, portuguese));
                }
                [kind, rank, country, north, east, english, portuguese, own] => {
                    let read = || {
                        Some(Place {
                            kind: PlaceKind::read(kind)?,
                            rank: rank.parse().ok()?,
                            country,
                            at: GeoPoint::new(north.parse().ok()?, east.parse().ok()?)?,
                            english,
                            portuguese,
                            own,
                        })
                    };
                    places.extend(read());
                }
                _ => {}
            }
        }
        // A map near a pole cannot be drawn: it is not offered.
        places.retain(|place: &Place| place.at.latitude().abs() <= f64::from(MAP_LIMITS.latitude));
        let folded = (places.iter())
            .map(|place| {
                let also = (COUNTRY_ALSO.iter())
                    .filter(|(_, code)| place.kind == PlaceKind::Country && *code == place.country)
                    .map(|(also, _)| (*also).to_owned());
                place.names().map(plain).chain(also).collect()
            })
            .collect();
        List {
            places,
            folded,
            countries,
        }
    })
}

/// How a place answers what was typed, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Whole,
    Starts,
    Word,
}

fn fit(name: &str, typed: &str) -> Option<Fit> {
    if name == typed {
        return Some(Fit::Whole);
    }
    if name.starts_with(typed) {
        return Some(Fit::Starts);
    }
    (typed.split(' '))
        .all(|word| name.split(' ').any(|of_name| of_name.starts_with(word)))
        .then_some(Fit::Word)
}

/// The places whose name has what was `typed`, at most `most`: the best fit
/// first, then the best known. A comma keeps those of a country: *paris,
/// fr*, *córdoba, espanha*.
pub fn search(typed: &str, most: usize) -> Vec<&'static Place> {
    let (typed, country) = match typed.split_once(',') {
        Some((typed, country)) => (plain(typed), plain(country)),
        None => (plain(typed), String::new()),
    };
    if typed.chars().count() < 2 {
        return Vec::new();
    }
    let list = list();
    let of_country = |place: &Place| {
        country.is_empty()
            || (list.countries.iter())
                .filter(|(code, ..)| *code == place.country)
                .any(|(code, english, portuguese)| {
                    code.to_lowercase() == country
                        || [english, portuguese]
                            .iter()
                            .any(|name| plain(name).starts_with(&country))
                })
    };
    let mut found: Vec<(Fit, u8, &'static Place)> = (list.places.iter().zip(&list.folded))
        .filter_map(|(place, names)| {
            let fit = names.iter().filter_map(|name| fit(name, &typed)).min()?;
            of_country(place).then_some((fit, place.rank, place))
        })
        .collect();
    found.sort_by_key(|(fit, rank, place)| (*fit, *rank, place.english));
    found.truncate(most);
    found.into_iter().map(|(.., place)| place).collect()
}

/// How close two places of one name are one place: a town and the island it
/// is on.
const SAME_PLACE_KM: f64 = 60.0;
/// How far from a town of a country what is in no country is still near it.
const NEAR_KM: f64 = 600.0;

fn apart_km(one: GeoPoint, other: GeoPoint) -> f64 {
    let (east, north) = one.to(other);
    east.hypot(north)
}

/// What a country is called that the list has under a longer or an older
/// name only.
const COUNTRY_ALSO: &[(&str, &str)] = &[
    ("united states", "US"),
    ("usa", "US"),
    ("eua", "US"),
    ("uk", "GB"),
    ("great britain", "GB"),
    ("china", "CN"),
    ("czechia", "CZ"),
    ("republica tcheca", "CZ"),
    ("bielorrussia", "BY"),
    ("the netherlands", "NL"),
    ("holland", "NL"),
    ("holanda", "NL"),
    ("turkiye", "TR"),
    ("bahamas", "BS"),
    ("gambia", "GM"),
    ("micronesia", "FM"),
    ("timor leste", "TL"),
    ("cote d ivoire", "CI"),
    ("burma", "MM"),
    ("congo", "CG"),
    ("dr congo", "CD"),
    ("vatican", "VA"),
    ("russian federation", "RU"),
    ("republic of korea", "KR"),
];
/// Countries of a country: where a place is, never the place itself.
const WITHIN: &[(&str, &str)] = &[
    ("england", "GB"),
    ("inglaterra", "GB"),
    ("scotland", "GB"),
    ("escocia", "GB"),
    ("wales", "GB"),
    ("pais de gales", "GB"),
];

/// The one place `name` means, near `country` when it is given: both in the
/// words of a plan. `None` for a name that is not in the list, or that two
/// places have.
pub(crate) fn the_one(name: &str, country: Option<&str>) -> Option<&'static Place> {
    let list = list();
    let name = plain(name);
    let mut found: Vec<&'static Place> = (list.places.iter().zip(&list.folded))
        .filter(|(_, names)| names.contains(&name))
        .map(|(place, _)| place)
        .collect();
    // What is called that comes before what also goes by it: the canyon,
    // not the village beside it.
    let called = |place: &&Place| [place.english, place.portuguese].map(plain).contains(&name);
    if found.iter().any(called) {
        found.retain(called);
    }
    if let Some(country) = country.map(plain).filter(|country| !country.is_empty()) {
        let code = (list.countries.iter())
            .find(|(code, english, portuguese)| {
                code.to_lowercase() == country
                    || plain(english) == country
                    || plain(portuguese) == country
            })
            .map(|(code, ..)| *code)
            .or_else(|| {
                (WITHIN.iter())
                    .find(|(also, _)| *also == country)
                    .map(|(_, code)| *code)
            })
            // A country by another of its names.
            .or_else(|| {
                let country = (list.places.iter().zip(&list.folded))
                    .find(|(place, names)| {
                        place.kind == PlaceKind::Country && names.contains(&country)
                    })?
                    .0;
                Some(country.country)
            })?;
        let near = |place: &Place| {
            place.country == code
                || (list.places.iter())
                    .filter(|town| town.kind == PlaceKind::Town && town.country == code)
                    .any(|town| apart_km(place.at, town.at) < NEAR_KM)
        };
        let inside: Vec<_> = (found.iter().copied())
            .filter(|place| place.country == code)
            .collect();
        found = match inside.is_empty() {
            true => found.into_iter().filter(|place| near(place)).collect(),
            false => inside,
        };
    }
    found.sort_by_key(|place| place.rank);
    let (first, rest) = found.split_first()?;
    rest.iter()
        .all(|other| apart_km(first.at, other.at) < SAME_PLACE_KM)
        .then_some(*first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(typed: &str) -> Vec<&'static str> {
        search(typed, 5).iter().map(|place| place.english).collect()
    }

    #[test]
    fn a_place_is_found_by_either_language_with_no_accent() {
        assert_eq!(named("everest")[0], "Mount Everest");
        assert_eq!(named("sao paulo")[0], "São Paulo");
        assert_eq!(named("veneza")[0], "Venice");
        assert_eq!(named("grand can")[0], "Grand Canyon");
        assert!(named("z").is_empty(), "one letter says nothing");
        assert!(named("nowhere at all").is_empty());
        let spain = search("cordoba, espanha", 5);
        assert!(spain.iter().all(|place| place.country == "ES"), "{spain:?}");
        assert!(!spain.is_empty());
    }

    #[test]
    fn a_plan_s_name_is_one_place_or_none() {
        let canyon = the_one("Grand Canyon", Some("United States")).unwrap();
        assert!((canyon.at.latitude() - 36.2).abs() < 0.5);
        assert!(the_one("Grand Canyon", Some("USA")).is_some());
        assert!(the_one("London", Some("UK")).is_some());
        assert!(the_one("London", Some("England")).is_some());
        assert_eq!(the_one("United States", None).unwrap().country, "US");
        assert_eq!(the_one("Vietnã", None).unwrap().country, "VN");
        assert!(the_one("Mount Everest", None).is_some());
        assert!(the_one("Mount Everest", Some("Nepal")).is_some());
        assert!(the_one("Evereste", Some("Nepal")).is_some());
        assert!(the_one("Mount Everest", Some("Brazil")).is_none());
        assert!(the_one("Atlantis", None).is_none());
        // There is one in Spain and one in Argentina.
        assert!(the_one("Córdoba", None).is_none());
        assert_eq!(the_one("Córdoba", Some("Spain")).unwrap().country, "ES");
        assert!(the_one("Córdoba", Some("Narnia")).is_none());
    }

    #[test]
    fn every_line_of_the_list_is_read() {
        let lines = LIST.lines().filter(|line| !line.starts_with('=')).count();
        let list = list();
        let polar = LIST
            .lines()
            .filter(|line| !line.starts_with('='))
            .filter_map(|line| line.split('\t').nth(3)?.parse::<f64>().ok())
            .filter(|north| north.abs() > f64::from(MAP_LIMITS.latitude))
            .count();
        assert_eq!(list.places.len() + polar, lines);
        for place in &list.places {
            assert!(!place.english.is_empty() && !place.portuguese.is_empty());
        }
    }
}
