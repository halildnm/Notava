use serde::{Deserialize, Serialize};

/// Phase 1 scaffold for Notava Linux AI features.
/// Phase 3 will implement Ollama auto-discovery, Gemini/OpenAI-compatible clients,
/// MusicBrainz/Wikipedia grounding, focused song & artist reports, Genius+AI annotations,
/// and the AI DJ engine inside this crate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCapabilities {
    pub ollama_auto_detect_planned: bool,
    pub genius_annotations_planned: bool,
    pub ai_dj_planned: bool,
    pub phase: &'static str,
}

impl Default for AiCapabilities {
    fn default() -> Self {
        Self {
            ollama_auto_detect_planned: true,
            genius_annotations_planned: true,
            ai_dj_planned: true,
            phase: "phase-3",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffold_reports_phase_3_roadmap() {
        let caps = AiCapabilities::default();
        assert_eq!(caps.phase, "phase-3");
        assert!(caps.ollama_auto_detect_planned);
    }
}
