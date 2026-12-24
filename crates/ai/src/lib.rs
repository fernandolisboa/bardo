//! Adapters for the decision engine, generative providers, voices, market
//! data, public video statistics, indexes of primary sources and Bardo's
//! own releases.

pub mod antigravity;
pub mod byteplus;
pub mod byteplus_clips;
pub mod chatgpt_plan;
pub mod chatgpt_plan_text;
pub mod claude;
pub mod claude_code;
pub mod claude_research;
pub mod claude_stream;
pub mod elevenlabs;
pub mod elevenlabs_dubbing;
pub mod firecrawl;
pub mod gemini;
pub mod gemini_figures;
pub mod gemini_speech;
pub mod gemini_stream;
pub mod gemini_text;
pub mod gemini_transcribe;
pub mod gemini_video;
pub mod github_releases;
pub mod google_clips;
pub mod higgsfield;
pub mod higgsfield_plan;
pub mod http;
pub mod idle;
pub mod jev;
pub mod key_check;
pub mod kling;
pub mod kling_takes;
pub mod lyria;
pub mod market;
pub mod mcp;
pub mod openai;
pub mod openai_images;
pub mod openai_research;
pub mod openai_stream;
pub mod openai_video;
pub mod retry;
pub mod sse;
pub mod youtube_stats;

pub use antigravity::LocalAntigravity;
pub use byteplus::BytePlusTakes;
pub use byteplus_clips::BytePlusClips;
pub use chatgpt_plan::ChatGptPlan;
pub use chatgpt_plan_text::ChatGptPlanText;
pub use claude::ClaudeTextGenerator;
pub use claude_code::LocalClaudeCode;
pub use claude_research::ClaudeWebResearcher;
pub use elevenlabs::{
    ElevenLabsAlignment, ElevenLabsMusic, ElevenLabsPreviews, ElevenLabsSpeech,
    ElevenLabsTranscription, ElevenLabsVoiceChanger, ElevenLabsVoiceIsolator, ElevenLabsVoices,
};
pub use elevenlabs_dubbing::ElevenLabsDubbing;
pub use firecrawl::FirecrawlIndexes;
pub use gemini::GeminiImages;
pub use gemini_speech::{GeminiSpeech, GeminiVoices};
pub use gemini_text::GeminiTextGenerator;
pub use gemini_transcribe::GeminiTranscription;
pub use gemini_video::GeminiVideoAnalyst;
pub use github_releases::GitHubReleases;
pub use google_clips::GoogleClips;
pub use higgsfield::{HiggsfieldClips, HiggsfieldTakes};
pub use higgsfield_plan::HiggsfieldPlan;
pub use jev::JevDecisionEngine;
pub use key_check::HttpKeyChecker;
pub use kling::KlingClips;
pub use kling_takes::KlingTakes;
pub use lyria::LyriaMusic;
pub use market::YouTubeMarketData;
pub use openai::OpenAiTextGenerator;
pub use openai_images::OpenAiImages;
pub use openai_research::OpenAiWebResearcher;
pub use openai_video::OpenAiVideoAnalyst;
pub use youtube_stats::YouTubeStats;
