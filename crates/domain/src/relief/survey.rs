//! Whose measurements a ground was made from, and the text each asks for.
//!
//! The texts are those of the elevation tiles' own page of attributions
//! (tilezen/joerd, `docs/attribution.md`). They are names and legal
//! notices: they stay as their owners wrote them, in every language.

/// A survey behind the elevation tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Survey {
    /// 3DEP (formerly NED), GMTED2010 and SRTM.
    Usgs,
    Etopo1,
    EuDem,
    ArcticDem,
    Canada,
    Austria,
    Australia,
    Mexico,
    NewZealand,
    Norway,
    UnitedKingdom,
}

impl Survey {
    pub const ALL: [Survey; 11] = [
        Survey::Usgs,
        Survey::Etopo1,
        Survey::EuDem,
        Survey::ArcticDem,
        Survey::Canada,
        Survey::Austria,
        Survey::Australia,
        Survey::Mexico,
        Survey::NewZealand,
        Survey::Norway,
        Survey::UnitedKingdom,
    ];

    /// The line its owner asks for.
    pub fn credit(self) -> &'static str {
        match self {
            Survey::Usgs => {
                "United States 3DEP (formerly NED) and global GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey"
            }
            Survey::Etopo1 => {
                "Global ETOPO1 terrain data: U.S. National Oceanic and Atmospheric Administration"
            }
            Survey::EuDem => {
                "Europe terrain data produced using Copernicus data and information funded by the European Union - EU-DEM layers"
            }
            Survey::ArcticDem => {
                "ArcticDEM terrain data: DEM(s) were created from DigitalGlobe, Inc., imagery and funded under National Science Foundation awards 1043681, 1559691, and 1542736"
            }
            Survey::Canada => {
                "Canada terrain data contains information licensed under the Open Government Licence – Canada"
            }
            Survey::Austria => {
                "Austria terrain data © offene Daten Österreichs – Digitales Geländemodell (DGM) Österreich"
            }
            Survey::Australia => {
                "Australia terrain data © Commonwealth of Australia (Geoscience Australia) 2017"
            }
            Survey::Mexico => "Mexico terrain data source: INEGI, Continental relief, 2016",
            Survey::NewZealand => {
                "New Zealand terrain data Copyright 2011 Crown copyright (c) Land Information New Zealand and the New Zealand Government (All rights reserved)"
            }
            Survey::Norway => "Norway terrain data © Kartverket",
            Survey::UnitedKingdom => {
                "United Kingdom terrain data © Environment Agency copyright and/or database right 2015. All rights reserved"
            }
        }
    }

    /// The survey of a source as a tile names it: the folder its file was
    /// in (`srtm/N27E086.tif`).
    fn of_source(source: &str) -> Option<Survey> {
        let folder = source.split('/').next().unwrap_or("").trim();
        Some(match folder {
            "srtm" | "gmted" | "ned" | "ned1" | "ned13" | "ned19" | "ned_topobathy" => Survey::Usgs,
            "etopo1" => Survey::Etopo1,
            "eudem" => Survey::EuDem,
            "pgdc_5m" => Survey::ArcticDem,
            "nrcan_cdem" => Survey::Canada,
            "austria" => Survey::Austria,
            "geoscience_au" => Survey::Australia,
            "mx_lidar" => Survey::Mexico,
            "nzlinz" => Survey::NewZealand,
            "kartverket" => Survey::Norway,
            "uk_lidar" => Survey::UnitedKingdom,
            _ => return None,
        })
    }

    /// The surveys of a ground, from what each of its tiles said of its
    /// sources. A name Bardo does not know, and a tile that names none,
    /// credit everyone: nobody whose work is shown goes without.
    pub fn of_tiles<'a>(tiles: impl IntoIterator<Item = Option<&'a str>>) -> Vec<Survey> {
        let mut found = std::collections::BTreeSet::new();
        for said in tiles {
            // Longer than this, the list may have been cut where it is kept.
            let Some(said) = said.filter(|said| !said.trim().is_empty() && said.len() < 1_900)
            else {
                return Self::ALL.to_vec();
            };
            for source in said.split(',') {
                match Self::of_source(source.trim()) {
                    Some(survey) => found.insert(survey),
                    None => return Self::ALL.to_vec(),
                };
            }
        }
        match found.is_empty() {
            true => Self::ALL.to_vec(),
            false => found.into_iter().collect(),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Survey::Usgs => "usgs",
            Survey::Etopo1 => "etopo1",
            Survey::EuDem => "eudem",
            Survey::ArcticDem => "arcticdem",
            Survey::Canada => "canada",
            Survey::Austria => "austria",
            Survey::Australia => "australia",
            Survey::Mexico => "mexico",
            Survey::NewZealand => "new_zealand",
            Survey::Norway => "norway",
            Survey::UnitedKingdom => "united_kingdom",
        }
    }

    /// The surveys `codes` name; all of them when one is unknown or there
    /// is none, as for a tile.
    pub fn from_codes(codes: &[String]) -> Vec<Survey> {
        let read: Option<Vec<Survey>> = codes
            .iter()
            .map(|code| Self::ALL.into_iter().find(|survey| survey.code() == code))
            .collect();
        read.filter(|read| !read.is_empty())
            .unwrap_or_else(|| Self::ALL.to_vec())
    }
}
