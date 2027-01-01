//! A 3D model's file coming into a video: a declared import (ADR-0056),
//! read by Bardo before anything opens it.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bardo_domain::{
    DeclarationDraft, DeclarationError, ImportedModel, MODEL_LIMITS, ModelDeclaration, ProjectFiles,
    VideoProjectId,
};
use bardo_media::three_d::model::{self, ModelRefusal};
use sha2::{Digest as _, Sha256};

use crate::Text;

/// Why a file did not come in.
#[derive(Debug, thiserror::Error)]
pub enum ModelImportError {
    #[error(transparent)]
    Declaration(#[from] DeclarationError),
    #[error("the file cannot be read")]
    Unreadable,
    #[error(transparent)]
    Refused(#[from] ModelRefusal),
    #[error("the file could not be copied into the project: {0}")]
    NotCopied(String),
}

impl ModelImportError {
    pub fn message(&self) -> Text {
        match self {
            Self::Declaration(error) => crate::declaration_message(*error),
            Self::Unreadable => Text::MediaImportUnreadable,
            Self::NotCopied(_) => Text::MediaImportNotSaved,
            Self::Refused(refusal) => match refusal {
                ModelRefusal::TooLarge => Text::ThreeDModelTooLarge,
                ModelRefusal::OtherFormat(Some("blend")) => Text::ThreeDModelBlend,
                ModelRefusal::OtherFormat(Some(_)) => Text::ThreeDModelOtherFormat,
                ModelRefusal::OtherFormat(None) => Text::ThreeDModelNoModel,
                ModelRefusal::Broken => Text::ThreeDModelBroken,
                ModelRefusal::Outside => Text::ThreeDModelOutside,
                ModelRefusal::Needs(_) => Text::ThreeDModelNeeds,
                ModelRefusal::Empty => Text::ThreeDModelEmpty,
            },
        }
    }
}

/// Brings a 3D model into one video. It holds no UI state, so the form moves
/// it to a background thread.
#[derive(Clone)]
pub struct ModelImport {
    pub(super) project: VideoProjectId,
    pub(super) files: Arc<dyn ProjectFiles>,
}

impl ModelImport {
    /// Reads the file at `path` and copies it in with its declaration. Give
    /// what comes back to [`crate::Bardo::take_scene_model`].
    pub fn run(
        &self,
        path: &Path,
        draft: &DeclarationDraft,
    ) -> Result<ImportedModel, ModelImportError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        // First: nothing is read for a declaration that cannot be kept.
        let declaration = ModelDeclaration::new(draft, now.as_secs())?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = read(path).ok_or(ModelImportError::Unreadable)?;
        let format = model::check(&name, &bytes)?;
        let file = format!("model-{}.{}", uuid::Uuid::new_v4(), format.extension());
        // What was read is what is kept, whatever becomes of the file.
        (self.files)
            .write(self.project, &file, &bytes)
            .map_err(|error| ModelImportError::NotCopied(error.to_string()))?;
        let digest = Sha256::digest(&bytes);
        Ok(ImportedModel {
            file,
            name,
            format,
            digest: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
            declaration,
        })
    }

    /// Removes the file of a model no scene took.
    pub fn undo(&self, model: &ImportedModel) {
        let _ = self.files.remove(self.project, &model.file);
    }

    /// Where its files are, to show them.
    pub fn path(&self, file: &str) -> PathBuf {
        self.files.path(self.project, file)
    }
}

/// The bytes at `path`: no more than what is enough to tell it is too large.
fn read(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MODEL_LIMITS.bytes + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}
