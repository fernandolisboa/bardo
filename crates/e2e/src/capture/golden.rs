//! The two briefs that stay the same from run to run, so that what
//! successive runs make can be watched side by side.

use std::path::Path;

use anyhow::{Context as _, ensure};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

/// `e2e/qa/golden-video.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Video {
    pub title: String,
    pub angle: String,
    pub first_line: String,
    pub niche: String,
    pub channel: String,
    /// Whom a reviewer reads its texts as.
    pub audience: String,
    pub facts: Vec<Entry>,
    pub myths: Vec<Entry>,
    /// The same story told for ten minutes, for what only a long video
    /// asks of a provider.
    pub long_title: String,
    pub long_angle: String,
    pub stories: Vec<Story>,
    /// The style the golden video is drawn and told in, as one learned from
    /// a reference is kept.
    pub style: Style,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Story {
    pub title: String,
    pub angle: String,
    pub first_line: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub name: String,
    pub render_line: String,
    /// What a learned style says, in its order.
    pub sections: [String; 6],
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub says: String,
    pub source: String,
}

/// `e2e/qa/golden-highlights.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Highlights {
    pub title: String,
    pub author: String,
    /// Where its page is.
    pub page: String,
    /// The file itself.
    pub address: String,
    pub license: String,
    pub license_page: String,
    pub sha256: String,
    pub bytes: u64,
    pub seconds: u64,
    /// How many highlights are made videos.
    pub make: usize,
}

fn read<T: serde::de::DeserializeOwned>(root: &Path, name: &str) -> anyhow::Result<T> {
    let file = root.join("e2e/qa").join(name);
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    toml::from_str(&text).with_context(|| format!("reading {}", file.display()))
}

impl Video {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        read(root, "golden-video.toml")
    }
}

impl Highlights {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        read(root, "golden-highlights.toml")
    }

    /// Where the interview comes from and by what right, for whoever keeps
    /// a video of it.
    pub fn source(&self) -> String {
        format!(
            "{}\n{}\n{} seconds\n{}\n{}\n{}\n{}\n",
            self.title,
            self.author,
            self.seconds,
            self.page,
            self.address,
            self.license,
            self.license_page
        )
    }

    /// Whether `file` is the interview the brief names, to the byte.
    pub fn check(&self, file: &Path) -> anyhow::Result<()> {
        let size = std::fs::metadata(file)
            .with_context(|| format!("reading {}", file.display()))?
            .len();
        ensure!(
            size == self.bytes,
            "the interview has {size} bytes, not {}",
            self.bytes
        );
        let mut hash = Sha256::new();
        std::io::copy(&mut std::fs::File::open(file)?, &mut hash)?;
        let print: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        ensure!(
            print == self.sha256,
            "the interview is not the one whose fingerprint the brief has"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_briefs_are_whole() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let video = Video::read(root).unwrap();
        assert!(video.facts.len() >= 3 && video.myths.len() >= 2);
        let highlights = Highlights::read(root).unwrap();
        assert!((600..=900).contains(&highlights.seconds));
        assert!(
            highlights
                .address
                .starts_with("https://images-assets.nasa.gov/")
        );
        assert_eq!(highlights.sha256.len(), 64);
        let wrong = root.join("e2e/qa/golden-highlights.toml");
        assert!(highlights.check(&wrong).is_err());
    }
}
