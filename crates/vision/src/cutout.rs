//! The product cut out of its photo (#300, ADR-0070): BiRefNet lite on
//! the processor. Its file is not among those the installer bundles; the
//! app downloads it on first use and hands its path in.

use std::path::Path;

use bardo_domain::{CutError, CutoutMask, CutoutModel, CutoutPhoto, ProductCutter, VisionError};

use crate::runtime::Model;

/// The manifest of the model a cut needs.
pub const CUTOUT_MANIFEST: &str = include_str!("../cutout.toml");

/// Free memory a cut needs, in bytes. One photo peaked at 1.25 GiB (the
/// spike), of which some 150 MB is Bardo itself.
pub const CUTOUT_MEMORY: u64 = 1_400_000_000;

#[derive(Debug, serde::Deserialize)]
struct Manifest {
    mirror: String,
    model: Vec<Entry>,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct Entry {
    file: String,
    /// Height and width.
    input: [usize; 2],
    mean: [f32; 3],
    std: [f32; 3],
    sha256: String,
    size: u64,
}

fn manifest() -> (String, Entry) {
    let manifest: Manifest = toml::from_str(CUTOUT_MANIFEST).expect("cutout.toml is valid");
    let entry = manifest.model.into_iter().next();
    (manifest.mirror, entry.expect("cutout.toml names a model"))
}

/// Cuts products out with ONNX Runtime.
pub struct OnnxCutter {
    mirror: String,
    entry: Entry,
}

impl OnnxCutter {
    pub fn new() -> Self {
        let (mirror, entry) = manifest();
        Self { mirror, entry }
    }
}

impl Default for OnnxCutter {
    fn default() -> Self {
        Self::new()
    }
}

/// The photo as the model takes it: each color over 255, less its mean,
/// over its spread, one color after the other.
fn prepared(photo: &CutoutPhoto, entry: &Entry) -> Vec<f32> {
    let points = photo.width * photo.height;
    let mut values = vec![0.0; 3 * points];
    for (at, pixel) in photo.rgb.as_chunks::<3>().0.iter().enumerate() {
        for (color, &value) in pixel.iter().enumerate() {
            values[color * points + at] =
                (f32::from(value) / 255.0 - entry.mean[color]) / entry.std[color];
        }
    }
    values
}

impl ProductCutter for OnnxCutter {
    fn model(&self) -> CutoutModel {
        let [height, width] = self.entry.input;
        CutoutModel {
            file: self.entry.file.clone(),
            url: format!("{}/{}", self.mirror, self.entry.file),
            sha256: self.entry.sha256.clone(),
            size: self.entry.size,
            input: (width as u32, height as u32),
            memory: CUTOUT_MEMORY,
        }
    }

    fn free_memory(&self) -> u64 {
        crate::free_memory()
    }

    fn mask(&self, model: &Path, photo: &CutoutPhoto) -> Result<CutoutMask, CutError> {
        let [height, width] = self.entry.input;
        if (photo.width, photo.height) != (width, height) || photo.rgb.len() != 3 * width * height {
            return Err(CutError::Failed(
                "the photo is not of its input size".into(),
            ));
        }
        let message = |error: VisionError| match error {
            VisionError::Failed(why) => why,
            other => other.to_string(),
        };
        // Loaded for this photo and dropped with this call: with the
        // memory arena off, what it took goes back to the system then.
        let mut model = Model::load_lean(model).map_err(|error| CutError::Model(message(error)))?;
        let mut outputs = model
            .run(&[1, 3, height, width], &prepared(photo, &self.entry))
            .map_err(|error| CutError::Failed(message(error)))?;
        if outputs.is_empty() {
            return Err(CutError::Failed("it gave no mask".into()));
        }
        CutoutMask::new(width, height, outputs.swap_remove(0))
            .ok_or_else(|| CutError::Failed("its mask is not whole".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_a_pinned_file_of_bardos_own_releases() {
        let model = OnnxCutter::new().model();
        assert_eq!(model.input, (768, 768));
        assert!(model.url.starts_with(
            "https://github.com/fernandolisboa/bardo/releases/download/cutout-models-"
        ));
        assert!(model.url.ends_with(&model.file));
        assert_eq!(model.sha256.len(), 64);
        assert!(model.size > 50_000_000);
        // The installer bundles every file of the other manifest.
        assert!(
            crate::pinned_files()
                .iter()
                .all(|file| file.file != model.file)
        );
    }

    #[test]
    fn every_source_may_be_used_and_passed_on() {
        let manifest: toml::Value = toml::from_str(CUTOUT_MANIFEST).unwrap();
        for (name, source) in manifest["sources"].as_table().unwrap() {
            assert_eq!(source["license"].as_str(), Some("MIT"), "{name}");
            assert_eq!(source["code"]["license"].as_str(), Some("MIT"), "{name}");
        }
    }

    #[test]
    fn a_photo_is_normalized_color_by_color() {
        let (_, entry) = manifest();
        let photo = CutoutPhoto {
            width: 2,
            height: 1,
            rgb: vec![255, 0, 255, 0, 255, 0],
        };
        let values = prepared(&photo, &entry);
        let high = |color: usize| (1.0 - entry.mean[color]) / entry.std[color];
        let low = |color: usize| -entry.mean[color] / entry.std[color];
        assert_eq!(values, [high(0), low(0), low(1), high(1), high(2), low(2)]);
    }

    #[test]
    fn a_photo_of_another_size_and_a_file_that_is_no_model_are_refused() {
        let cutter = OnnxCutter::new();
        let photo = |side: usize| CutoutPhoto {
            width: side,
            height: side,
            rgb: vec![0; 3 * side * side],
        };
        let nowhere = Path::new("no-such-model.onnx");
        assert!(matches!(
            cutter.mask(nowhere, &photo(8)),
            Err(CutError::Failed(_))
        ));
        assert!(matches!(
            cutter.mask(nowhere, &photo(768)),
            Err(CutError::Model(_))
        ));
    }
}
