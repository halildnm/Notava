pub mod grounding;
pub mod models;
pub mod providers;

pub use models::{
    AiConfig, AiDjResult, AiDjTrackIdea, AiProviderKind, ArtistAiReport, SongAiReport,
};
pub use providers::{detect_ollama_models, extract_json_object, test_connection};

use notava_core::{ArtistPage, Lang, Song};

/// High-level Notava AI Music Intelligence engine supporting Free Keyless grounding,
/// local Ollama, Google Gemini, and OpenAI-compatible providers.
pub struct AiEngine;

impl AiEngine {
    pub async fn song_report(
        song: &Song,
        lyrics_snippet: Option<&str>,
        config: &AiConfig,
        lang: Lang,
    ) -> SongAiReport {
        let query = format!("{} {}", song.title, song.artist);
        let (wiki, mb) = tokio::join!(
            grounding::fetch_wikipedia_summary(&query, lang),
            grounding::fetch_musicbrainz_info(&song.artist, &song.title),
        );
        if config.provider == AiProviderKind::FreeKeyless {
            return grounding::build_fallback_song_report(
                song,
                wiki.as_deref(),
                mb.as_deref(),
                lang,
            );
        }
        let target_lang = if lang == Lang::Tr {
            "Turkish"
        } else {
            "English"
        };
        let sys = "You are a concise musicologist. Respond ONLY with a valid JSON object matching the requested schema.";
        let prompt = format!(
            "Analyze the song '{}' by '{}' in {target_lang}.\nGrounding wiki: {}\nMusicBrainz: {}\nLyrics snippet: {}\nReturn JSON: {{\"primary_genre\":\"\",\"era\":\"\",\"mood_tags\":[\"\",\"\"],\"overview\":\"\",\"significance\":\"\",\"musical_analysis\":\"\",\"lyrical_themes\":\"\"}}",
            song.title,
            song.artist,
            wiki.as_deref().unwrap_or("none"),
            mb.as_deref().unwrap_or("none"),
            lyrics_snippet.unwrap_or("none").chars().take(500).collect::<String>(),
        );
        match providers::generate_text(config, sys, &prompt).await {
            Ok(raw) => {
                if let Some(json_str) = providers::extract_json_object(&raw) {
                    if let Ok(mut report) = serde_json::from_str::<SongAiReport>(&json_str) {
                        report.source_label =
                            format!("{} ({})", config.provider.as_str(), config.model);
                        return report;
                    }
                }
                let mut fb = grounding::build_fallback_song_report(
                    song,
                    Some(raw.trim()),
                    mb.as_deref(),
                    lang,
                );
                fb.source_label = format!("{} ({})", config.provider.as_str(), config.model);
                fb
            }
            Err(_) => {
                grounding::build_fallback_song_report(song, wiki.as_deref(), mb.as_deref(), lang)
            }
        }
    }

    pub async fn artist_report(
        artist: &ArtistPage,
        config: &AiConfig,
        lang: Lang,
    ) -> ArtistAiReport {
        let wiki = grounding::fetch_wikipedia_summary(&artist.name, lang).await;
        if config.provider == AiProviderKind::FreeKeyless {
            return grounding::build_fallback_artist_report(artist, wiki.as_deref(), lang);
        }
        let target_lang = if lang == Lang::Tr {
            "Turkish"
        } else {
            "English"
        };
        let top_tracks: Vec<&str> = artist
            .top_songs
            .iter()
            .take(5)
            .map(|s| s.title.as_str())
            .collect();
        let sys = "You are a concise music historian. Respond ONLY with a valid JSON object.";
        let prompt = format!(
            "Write an artist profile for '{}' in {target_lang}.\nBio: {}\nWiki: {}\nTop songs: {}\nReturn JSON: {{\"primary_genre\":\"\",\"origin\":\"\",\"active_years\":\"\",\"overview\":\"\",\"musical_style\":\"\",\"key_milestones\":[\"\"],\"fun_facts\":[\"\"]}}",
            artist.name,
            artist.description.as_deref().unwrap_or("none"),
            wiki.as_deref().unwrap_or("none"),
            top_tracks.join(", "),
        );
        match providers::generate_text(config, sys, &prompt).await {
            Ok(raw) => {
                if let Some(json_str) = providers::extract_json_object(&raw) {
                    if let Ok(mut report) = serde_json::from_str::<ArtistAiReport>(&json_str) {
                        report.source_label =
                            format!("{} ({})", config.provider.as_str(), config.model);
                        return report;
                    }
                }
                grounding::build_fallback_artist_report(artist, Some(raw.trim()), lang)
            }
            Err(_) => grounding::build_fallback_artist_report(artist, wiki.as_deref(), lang),
        }
    }

    pub async fn explain_lyric_line(
        song: &Song,
        line: &str,
        config: &AiConfig,
        lang: Lang,
    ) -> String {
        if config.provider == AiProviderKind::FreeKeyless {
            return if lang == Lang::Tr {
                "Bu satır için Genius notu bulunamadı. Özel açıklama için Ayarlar > Notava AI bölümünden Ollama, Gemini veya OpenAI uyumlu bir model seç.".into()
            } else {
                "No Genius annotation found for this line. Configure Ollama, Gemini, or an OpenAI-compatible model in Settings > Notava AI for AI explanations.".into()
            };
        }
        let target_lang = if lang == Lang::Tr {
            "Turkish"
        } else {
            "English"
        };
        let sys = "Explain the given song lyric line briefly in 2-3 clear sentences.";
        let prompt = format!(
            "Song: '{}' by '{}'. Explain this lyric line in {target_lang}: \"{}\"",
            song.title, song.artist, line
        );
        providers::generate_text(config, sys, &prompt)
            .await
            .unwrap_or_else(|e| format!("AI error: {e}"))
    }

    pub async fn curate_ai_dj(
        prompt: &str,
        seed_song: Option<&Song>,
        taste_artists: &[String],
        config: &AiConfig,
        lang: Lang,
    ) -> AiDjResult {
        if config.provider == AiProviderKind::FreeKeyless {
            return grounding::build_fallback_dj(prompt, seed_song, lang);
        }
        let target_lang = if lang == Lang::Tr {
            "Turkish"
        } else {
            "English"
        };
        let sys = "You are an expert music DJ curator. Respond ONLY with valid JSON containing 10 real, well-known songs matching the prompt.";
        let user_prompt = format!(
            "Create a playlist in {target_lang} for mood: \"{}\"\nSeed track: {}\nListener taste artists: {}\nReturn JSON: {{\"session_title\":\"\",\"curator_note\":\"\",\"mood_tags\":[\"\",\"\"],\"tracks\":[{{\"title\":\"\",\"artist\":\"\",\"reason\":\"\"}}]}}",
            prompt.trim(),
            seed_song
                .map(|s| format!("{} - {}", s.title, s.artist))
                .unwrap_or_else(|| "none".into()),
            taste_artists.join(", "),
        );
        match providers::generate_text(config, sys, &user_prompt).await {
            Ok(raw) => {
                if let Some(json_str) = providers::extract_json_object(&raw) {
                    if let Ok(mut parsed) = serde_json::from_str::<AiDjResult>(&json_str) {
                        if !parsed.tracks.is_empty() {
                            parsed.source_label =
                                format!("{} ({})", config.provider.as_str(), config.model);
                            return parsed;
                        }
                    }
                }
                grounding::build_fallback_dj(prompt, seed_song, lang)
            }
            Err(_) => grounding::build_fallback_dj(prompt, seed_song, lang),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_from_markdown_fence() {
        let fenced = "Sure!\n```json\n{\"session_title\":\"Night\",\"tracks\":[]}\n```\n";
        let got = extract_json_object(fenced).unwrap();
        let val: serde_json::Value = serde_json::from_str(&got).unwrap();
        assert_eq!(val["session_title"], "Night");
    }

    #[test]
    fn fallback_song_report_populates_localized_fields() {
        let song = Song {
            video_id: "abcdefghijk".into(),
            title: "Yollar".into(),
            artist: "Test Artist".into(),
            artist_id: None,
            album_id: None,
            album_name: Some("Test Album".into()),
            thumbnail_url: None,
            duration_text: Some("3:45".into()),
            duration_secs: Some(225),
            is_explicit: false,
            is_video: false,
            local_path: None,
        };
        let r = grounding::build_fallback_song_report(&song, None, None, Lang::Tr);
        assert!(r.overview.contains("Yollar"));
        assert_eq!(r.primary_genre, "Müzik");
    }
}
