//! The models one video is made with (#607, ADR-0061 as amended): the text,
//! picture and clip models and the motion guide renderer the user picked
//! for that video. Each one left out follows the video's channel (or what a
//! loose video holds), and then Settings, as every video did before.
//!
//! Nothing here runs by itself: a video has a choice of its own only once
//! the user picks one, and what was already made keeps what made it.

use std::fmt;

use crate::{ClipModelError, ClipModelRef, GuideRendererId, ImageModelRef, TextProvider};

/// Who writes a channel's or a video's text, and with which main model.
/// Always valid: present, no spaces, within limits (the rules of
/// [`ClipModelRef`]). Whether the model is offered is the app's to check;
/// one its provider retired is read as its replacement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextModelRef {
    provider: TextProvider,
    model: String,
}

impl TextModelRef {
    pub fn new(provider: TextProvider, model: &str) -> Result<Self, ClipModelError> {
        // The same rules as a picture model's name.
        let checked = ImageModelRef::new(provider.provider(), model)?;
        Ok(Self {
            provider,
            model: checked.model().to_owned(),
        })
    }

    pub fn provider(&self) -> TextProvider {
        self.provider
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

impl fmt::Display for TextModelRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.provider, self.model)
    }
}

/// What a video picked for itself. `None` follows its channel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoModels {
    /// Who writes the video's text.
    pub text: Option<TextModelRef>,
    /// What draws the video's pictures.
    pub picture: Option<ImageModelRef>,
    /// What animates the video's clips, unless a scene picks another. It
    /// comes before the model a way to produce names.
    pub clip: Option<ClipModelRef>,
    /// What draws the video's motion guides.
    pub guide: Option<GuideRendererId>,
}

impl VideoModels {
    /// Whether the video follows its channel for all of them.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Provider;

    #[test]
    fn a_text_model_is_present_and_has_no_spaces() {
        let model = TextModelRef::new(TextProvider::OpenAi, " gpt-6.3-astra ").unwrap();
        assert_eq!(model.provider(), TextProvider::OpenAi);
        assert_eq!(model.model(), "gpt-6.3-astra");
        assert_eq!(model.to_string(), "openai:gpt-6.3-astra");
        for (text, error) in [
            ("  ", ClipModelError::Required),
            ("gpt 6", ClipModelError::HasSpaces),
            (&"g".repeat(101), ClipModelError::TooLong),
        ] {
            assert_eq!(TextModelRef::new(TextProvider::Claude, text), Err(error));
        }
    }

    #[test]
    fn a_video_with_one_model_of_its_own_is_not_empty() {
        assert!(VideoModels::default().is_empty());
        let own = VideoModels {
            picture: Some(ImageModelRef::new(Provider::Gemini, "nano").unwrap()),
            ..VideoModels::default()
        };
        assert!(!own.is_empty());
    }
}
