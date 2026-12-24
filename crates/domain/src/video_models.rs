//! The models one video is made with (#607, ADR-0061 as amended): the text,
//! picture and clip models and the motion guide renderer the user picked
//! for that video. Each one left out follows the video's channel (or what a
//! loose video holds), and then Settings, as every video did before.
//!
//! Nothing here runs by itself: a video has a choice of its own only once
//! the user picks one, and what was already made keeps what made it.

use std::fmt;
use std::str::FromStr;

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

impl FromStr for TextModelRef {
    type Err = InvalidChecker;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.split_once(':')
            .and_then(|(code, model)| {
                let provider = TextProvider::ALL
                    .into_iter()
                    .find(|provider| provider.code() == code)?;
                TextModelRef::new(provider, model).ok()
            })
            .ok_or_else(|| InvalidChecker(text.to_owned()))
    }
}

/// Who does Bardo's AI checks of what was written (#787): the dossier check
/// of a script, the claims check of an ad, the review of found media.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Checker {
    /// The text model in force for the video when the check runs.
    #[default]
    SameAsWriter,
    /// This model, whoever writes; the writer's own may be named too.
    Model(TextModelRef),
}

impl Checker {
    /// The model named, when one is.
    pub fn model(&self) -> Option<&TextModelRef> {
        match self {
            Checker::SameAsWriter => None,
            Checker::Model(model) => Some(model),
        }
    }
}

/// How a checker that is the writer is kept.
const WRITER: &str = "writer";

impl fmt::Display for Checker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Checker::SameAsWriter => f.write_str(WRITER),
            Checker::Model(model) => model.fmt(f),
        }
    }
}

/// A checker, or a model named for one kind of work, as kept does not read. It is never taken for another: the
/// text would go to a provider the user did not pick for it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a model for the work: {0}")]
pub struct InvalidChecker(String);

impl FromStr for Checker {
    type Err = InvalidChecker;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == WRITER {
            return Ok(Checker::SameAsWriter);
        }
        text.parse().map(Checker::Model)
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
    /// Who checks what is written for the video.
    pub checker: Option<Checker>,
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
    fn a_checker_is_kept_as_text_and_never_read_as_another() {
        let astra = TextModelRef::new(TextProvider::OpenAi, "gpt-6.3-astra").unwrap();
        for (checker, text) in [
            (Checker::SameAsWriter, "writer"),
            (Checker::Model(astra), "openai:gpt-6.3-astra"),
        ] {
            assert_eq!(checker.to_string(), text);
            assert_eq!(text.parse(), Ok(checker));
        }
        for text in ["", "openai", "openai:", "mistral:large", "openai:gpt 6"] {
            assert_eq!(text.parse::<Checker>(), Err(InvalidChecker(text.into())));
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
