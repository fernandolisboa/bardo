//! The elevation tiles the ground of a relief map is made from (#735,
//! docs/spec/3d-scenes.md § *Relief map*): Terrain Tiles, in Amazon's public
//! data, with no key. The fetcher's rules hold, with that host alone.

use bardo_domain::BankError;

use crate::Fetcher;

/// The one host the tiles come from.
const HOST: &str = "s3.amazonaws.com";
/// Where a tile names the surveys it was made from.
const SURVEYS: &str = "x-amz-meta-x-imagery-sources";

/// A tile as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevationTile {
    /// Read and checked by whoever asked.
    pub bytes: Vec<u8>,
    /// The surveys it says it was made from; `None` when it does not say.
    pub surveys: Option<String>,
}

/// Where elevation tiles come from.
pub trait ElevationTiles: Send + Sync {
    /// The tile at `path`, of at most `limit` bytes.
    fn tile(&self, path: &str, limit: u64) -> Result<ElevationTile, BankError>;
}

/// Terrain Tiles on AWS.
#[derive(Clone)]
pub struct TerrainTiles(Fetcher);

impl TerrainTiles {
    pub fn new(fetcher: &Fetcher) -> Self {
        Self(fetcher.clone())
    }
}

impl ElevationTiles for TerrainTiles {
    fn tile(&self, path: &str, limit: u64) -> Result<ElevationTile, BankError> {
        let url = format!("https://{HOST}/elevation-tiles-prod/{path}");
        let (bytes, surveys) = self.0.elevation_tile(HOST, &url, limit, SURVEYS)?;
        Ok(ElevationTile { bytes, surveys })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use bardo_domain::FetchRefusal;

    use super::*;
    use crate::fetcher::{Wire, WireAnswer, WireError};

    /// Answers every request with one answer, and keeps what was asked.
    struct One {
        answer: (u16, Vec<(String, String)>, Vec<u8>),
        asked: Mutex<Vec<String>>,
    }

    impl Wire for One {
        fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<WireAnswer, WireError> {
            assert_eq!(headers.len(), 1, "who asks, and no more");
            self.asked.lock().unwrap().push(url.to_owned());
            let (status, headers, body) = self.answer.clone();
            Ok(WireAnswer {
                status,
                headers,
                body: Box::new(std::io::Cursor::new(body)),
            })
        }
    }

    fn tiles(status: u16, headers: &[(&str, &str)], body: &[u8]) -> (Arc<One>, TerrainTiles) {
        let headers = headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let wire = Arc::new(One {
            answer: (status, headers, body.to_vec()),
            asked: Mutex::default(),
        });
        let fetcher = Fetcher::new(Arc::clone(&wire) as _);
        (wire, TerrainTiles::new(&fetcher))
    }

    #[test]
    fn a_tile_comes_with_the_surveys_it_names() {
        let (wire, tiles) = tiles(200, &[(SURVEYS, "srtm/N36W112.tif")], b"a tile");
        let tile = tiles.tile("terrarium/9/96/200.png", 100).unwrap();
        assert_eq!(tile.bytes, b"a tile");
        assert_eq!(tile.surveys.as_deref(), Some("srtm/N36W112.tif"));
        assert_eq!(
            *wire.asked.lock().unwrap(),
            ["https://s3.amazonaws.com/elevation-tiles-prod/terrarium/9/96/200.png"]
        );
    }

    #[test]
    fn nothing_else_answers_and_nothing_large_is_read() {
        let (_, away) = tiles(302, &[("location", "https://example.com/tile.png")], b"");
        assert_eq!(
            away.tile("a.png", 100).unwrap_err(),
            BankError::Refused(FetchRefusal::Redirect)
        );
        let (_, large) = tiles(200, &[], &[0; 101]);
        assert_eq!(
            large.tile("a.png", 100).unwrap_err(),
            BankError::Refused(FetchRefusal::TooLarge)
        );
        let (_, gone) = tiles(404, &[], b"");
        assert_eq!(gone.tile("a.png", 100).unwrap_err(), BankError::Gone);
    }
}
