use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricWord {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_ms: u64,
    pub end_ms: Option<u64>,
    pub text: String,
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsProvider {
    BetterLyrics,
    LyricsPlus,
    LrcLib,
    YouTubeMusic,
}

impl LyricsProvider {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::BetterLyrics => "BetterLyrics",
            Self::LyricsPlus => "LyricsPlus",
            Self::LrcLib => "LRCLIB",
            Self::YouTubeMusic => "YouTube Music",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsResult {
    pub provider: LyricsProvider,
    pub synced: bool,
    pub word_synced: bool,
    pub lines: Vec<LyricLine>,
}

impl LyricsResult {
    /// Returns the index of the active lyric line at `position_ms`.
    pub fn active_line_index(&self, position_ms: u64) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let mut idx = None;
        for (i, line) in self.lines.iter().enumerate() {
            if line.time_ms <= position_ms {
                idx = Some(i);
            } else {
                break;
            }
        }
        idx
    }
}
