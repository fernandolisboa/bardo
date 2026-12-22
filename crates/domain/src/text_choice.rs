//! Who does Bardo's text and research (#570, ADR-0061 §1-2): one choice
//! for all text, one for research on the web, each Claude until the user
//! picks another.

use std::fmt;

use crate::{GenerationPresets, Provider};

/// Who writes Bardo's text: one setting for every text task, with that
/// provider's main and quick model (ADR-0061 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextProvider {
    /// Claude, by its route (ADR-0060): the default.
    #[default]
    Claude,
    /// OpenAI's GPT models, with the user's OpenAI key.
    OpenAi,
    /// Google's Gemini models, with the user's Gemini key.
    Google,
}

impl TextProvider {
    /// In the order Settings lists them.
    pub const ALL: [TextProvider; 3] = [
        TextProvider::Claude,
        TextProvider::OpenAi,
        TextProvider::Google,
    ];

    /// As stored. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            TextProvider::Claude => "claude",
            TextProvider::OpenAi => "openai",
            TextProvider::Google => "google",
        }
    }

    /// The stored code read back; an unknown one is Claude, so a database
    /// a later Bardo wrote never sends text somewhere by itself.
    pub fn from_code(code: &str) -> Self {
        TextProvider::ALL
            .into_iter()
            .find(|provider| provider.code() == code)
            .unwrap_or_default()
    }

    /// The provider whose key pays it, whose rates price it and whose
    /// budget holds it. Claude's plan route is the Claude route's to pick.
    pub fn provider(self) -> Provider {
        match self {
            TextProvider::Claude => Provider::Claude,
            TextProvider::OpenAi => Provider::OpenAi,
            TextProvider::Google => Provider::Gemini,
        }
    }
}

impl fmt::Display for TextProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Who researches on the web (ADR-0061 §1, ADR-0037): a setting of its
/// own, never changed by the text provider's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ResearchProvider {
    /// Claude through its API key, whatever the Claude route (#550).
    #[default]
    Claude,
    /// OpenAI's web search, with the user's OpenAI key and main model.
    OpenAi,
    /// Listed for the reason it is not offered: Google takes no cap of its
    /// own on what a research reads, so its cost has no ceiling (#567).
    Google,
}

impl ResearchProvider {
    /// In the order Settings lists them, the one not offered included.
    pub const ALL: [ResearchProvider; 3] = [
        ResearchProvider::Claude,
        ResearchProvider::OpenAi,
        ResearchProvider::Google,
    ];

    /// As stored. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            ResearchProvider::Claude => "claude",
            ResearchProvider::OpenAi => "openai",
            ResearchProvider::Google => "google",
        }
    }

    /// The stored code read back; an unknown one, or one not offered, is
    /// Claude.
    pub fn from_code(code: &str) -> Self {
        ResearchProvider::ALL
            .into_iter()
            .find(|provider| provider.code() == code && provider.offered())
            .unwrap_or_default()
    }

    /// Whether Bardo researches with it: only where the pages a research
    /// read come back and its limits hold as the provider's own caps.
    pub fn offered(self) -> bool {
        self != ResearchProvider::Google
    }

    /// The provider whose key pays it.
    pub fn provider(self) -> Provider {
        match self {
            ResearchProvider::Claude => Provider::Claude,
            ResearchProvider::OpenAi => Provider::OpenAi,
            ResearchProvider::Google => Provider::Gemini,
        }
    }
}

/// Who writes down what a recording says, word by word, with each word's
/// time (#574, ADR-0061): the captures' script check reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TranscriptionProvider {
    /// ElevenLabs speech-to-text, as before.
    #[default]
    ElevenLabs,
    /// Gemini Transcribe, on the Gemini key.
    Google,
}

impl TranscriptionProvider {
    /// In the order Settings lists them.
    pub const ALL: [TranscriptionProvider; 2] = [
        TranscriptionProvider::ElevenLabs,
        TranscriptionProvider::Google,
    ];

    /// As stored. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            TranscriptionProvider::ElevenLabs => "elevenlabs",
            TranscriptionProvider::Google => "google",
        }
    }

    /// The stored code read back; an unknown one is ElevenLabs.
    pub fn from_code(code: &str) -> Self {
        TranscriptionProvider::ALL
            .into_iter()
            .find(|provider| provider.code() == code)
            .unwrap_or_default()
    }

    /// The provider whose key pays it and whose adapter does it.
    pub fn provider(self) -> Provider {
        match self {
            TranscriptionProvider::ElevenLabs => Provider::ElevenLabs,
            TranscriptionProvider::Google => Provider::Gemini,
        }
    }

    /// The choice that `provider` does; `None` for a provider that does
    /// not transcribe.
    pub fn of(provider: Provider) -> Option<Self> {
        TranscriptionProvider::ALL
            .into_iter()
            .find(|choice| choice.provider() == provider)
    }
}

/// The model ElevenLabs reads narration and voice samples with (#732): one
/// setting for every ElevenLabs voice. Google's voices have their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NarrationModel {
    /// Multilingual v2: steady over long texts, and takes every preset.
    #[default]
    MultilingualV2,
    /// Eleven v4: more expressive; takes stability and similarity only.
    V4,
}

impl NarrationModel {
    /// In the order Settings lists them.
    pub const ALL: [NarrationModel; 2] = [NarrationModel::MultilingualV2, NarrationModel::V4];

    /// As stored, which is also ElevenLabs' name for it. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            NarrationModel::MultilingualV2 => "eleven_multilingual_v2",
            NarrationModel::V4 => "eleven_v4",
        }
    }

    /// The stored code read back; an unknown one is Multilingual v2.
    pub fn from_code(code: &str) -> Self {
        NarrationModel::ALL
            .into_iter()
            .find(|model| model.code() == code)
            .unwrap_or_default()
    }

    /// Whether style exaggeration and speed change how it reads.
    pub fn takes_style_and_speed(self) -> bool {
        self == NarrationModel::MultilingualV2
    }

    /// `presets` with what the model ignores at its default, so two that
    /// sound the same are equal.
    pub fn heard(self, presets: GenerationPresets) -> GenerationPresets {
        if self.takes_style_and_speed() {
            return presets;
        }
        let unset = GenerationPresets::default();
        GenerationPresets {
            style: unset.style,
            speed: unset.speed,
            ..presets
        }
    }
}

/// Who analyses a reference video's file (#588, ADR-0052 amendment):
/// Google, as before, or OpenAI's GPT-6.3 Astra reading it locally. A
/// YouTube link is always analysed by Google, which reads it from its
/// address; OpenAI reads no address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoAnalysisProvider {
    /// Gemini, on the Gemini key.
    #[default]
    Google,
    /// GPT-6.3 Astra with client reads, on the OpenAI key.
    OpenAi,
}

impl VideoAnalysisProvider {
    /// In the order Settings lists them.
    pub const ALL: [VideoAnalysisProvider; 2] =
        [VideoAnalysisProvider::Google, VideoAnalysisProvider::OpenAi];

    /// As stored. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            VideoAnalysisProvider::Google => "google",
            VideoAnalysisProvider::OpenAi => "openai",
        }
    }

    /// The stored code read back; an unknown one is Google.
    pub fn from_code(code: &str) -> Self {
        VideoAnalysisProvider::ALL
            .into_iter()
            .find(|provider| provider.code() == code)
            .unwrap_or_default()
    }

    /// The provider whose key pays it and whose adapter does it.
    pub fn provider(self) -> Provider {
        match self {
            VideoAnalysisProvider::Google => Provider::Gemini,
            VideoAnalysisProvider::OpenAi => Provider::OpenAi,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_analysis_codes_read_back_and_unknown_ones_are_google() {
        for provider in VideoAnalysisProvider::ALL {
            assert_eq!(VideoAnalysisProvider::from_code(provider.code()), provider);
        }
        assert_eq!(
            VideoAnalysisProvider::from_code("sora"),
            VideoAnalysisProvider::Google
        );
        assert_eq!(
            VideoAnalysisProvider::default().provider(),
            Provider::Gemini
        );
        assert_eq!(VideoAnalysisProvider::OpenAi.provider(), Provider::OpenAi);
    }

    #[test]
    fn narration_model_codes_read_back_and_unknown_ones_are_multilingual_v2() {
        for model in NarrationModel::ALL {
            assert_eq!(NarrationModel::from_code(model.code()), model);
        }
        assert_eq!(
            NarrationModel::from_code("eleven_v5"),
            NarrationModel::MultilingualV2
        );
    }

    #[test]
    fn eleven_v4_hears_stability_and_similarity_only() {
        let presets = GenerationPresets {
            stability: 20,
            similarity: 90,
            style: 40,
            speed: 115,
        };
        assert_eq!(NarrationModel::MultilingualV2.heard(presets), presets);
        assert_eq!(
            NarrationModel::V4.heard(presets),
            GenerationPresets {
                stability: 20,
                similarity: 90,
                ..GenerationPresets::default()
            }
        );
    }

    #[test]
    fn transcription_codes_read_back_and_unknown_ones_are_elevenlabs() {
        for provider in TranscriptionProvider::ALL {
            assert_eq!(TranscriptionProvider::from_code(provider.code()), provider);
            assert_eq!(
                TranscriptionProvider::of(provider.provider()),
                Some(provider)
            );
        }
        assert_eq!(
            TranscriptionProvider::from_code("whisper"),
            TranscriptionProvider::ElevenLabs
        );
        assert_eq!(
            TranscriptionProvider::default().provider(),
            Provider::ElevenLabs
        );
        assert_eq!(TranscriptionProvider::of(Provider::Claude), None);
    }

    #[test]
    fn codes_read_back_and_unknown_ones_are_claude() {
        for provider in TextProvider::ALL {
            assert_eq!(TextProvider::from_code(provider.code()), provider);
        }
        assert_eq!(TextProvider::from_code("mistral"), TextProvider::Claude);
        assert_eq!(TextProvider::from_code(""), TextProvider::Claude);
        assert_eq!(
            ResearchProvider::from_code("openai"),
            ResearchProvider::OpenAi
        );
        assert_eq!(
            ResearchProvider::from_code("google"),
            ResearchProvider::Claude,
            "a research provider not offered is never read back"
        );
        assert_eq!(ResearchProvider::from_code("x"), ResearchProvider::Claude);
    }

    #[test]
    fn each_choice_is_paid_by_its_provider() {
        assert_eq!(TextProvider::Claude.provider(), Provider::Claude);
        assert_eq!(TextProvider::OpenAi.provider(), Provider::OpenAi);
        assert_eq!(TextProvider::Google.provider(), Provider::Gemini);
        assert_eq!(ResearchProvider::OpenAi.provider(), Provider::OpenAi);
        assert!(ResearchProvider::Claude.offered());
        assert!(ResearchProvider::OpenAi.offered());
        assert!(!ResearchProvider::Google.offered());
    }
}
