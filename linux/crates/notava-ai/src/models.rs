use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    FreeKeyless,
    Ollama,
    Gemini,
    OpenAiCompatible,
}

impl AiProviderKind {
    pub fn from_setting(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "ollama" => Self::Ollama,
            "gemini" => Self::Gemini,
            "openai_compatible" | "openai" => Self::OpenAiCompatible,
            _ => Self::FreeKeyless,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::FreeKeyless => "free_keyless",
            Self::Ollama => "ollama",
            Self::Gemini => "gemini",
            Self::OpenAiCompatible => "openai_compatible",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub provider: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProviderKind::FreeKeyless,
            base_url: "http://127.0.0.1:11434".to_string(),
            model: "llama3.2".to_string(),
            api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SongAiReport {
    pub primary_genre: String,
    pub era: Option<String>,
    pub mood_tags: Vec<String>,
    pub overview: String,
    pub significance: String,
    pub musical_analysis: String,
    pub lyrical_themes: Option<String>,
    pub source_label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArtistAiReport {
    pub primary_genre: String,
    pub origin: Option<String>,
    pub active_years: Option<String>,
    pub overview: String,
    pub musical_style: String,
    pub key_milestones: Vec<String>,
    pub fun_facts: Vec<String>,
    pub source_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiDjTrackIdea {
    pub title: String,
    pub artist: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AiDjResult {
    pub session_title: String,
    pub curator_note: String,
    pub mood_tags: Vec<String>,
    pub tracks: Vec<AiDjTrackIdea>,
    pub source_label: String,
}
