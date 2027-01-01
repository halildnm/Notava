use crate::models::{AiDjResult, AiDjTrackIdea, ArtistAiReport, SongAiReport};
use notava_core::{ArtistPage, Lang, Song};
use serde_json::Value;
use std::time::Duration;

fn build_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Notava-Linux/1.0 (+https://github.com/halildnm/Notava)")
        .build()
        .ok()
}

/// Fetches a concise Wikipedia summary for grounding song/artist reports (keyless & free).
pub async fn fetch_wikipedia_summary(query: &str, lang: Lang) -> Option<String> {
    let client = build_client()?;
    let encoded: String = url::form_urlencoded::byte_serialize(query.trim().as_bytes()).collect();
    let host = if lang == Lang::Tr { "tr" } else { "en" };
    let search_url = format!(
        "https://{host}.wikipedia.org/w/api.php?action=opensearch&search={encoded}&limit=1&format=json"
    );
    let resp = client.get(&search_url).send().await.ok()?;
    let arr: Value = resp.json().await.ok()?;
    let title = arr
        .get(1)
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)?;
    let slug = title.replace(' ', "_");
    let sum_url = format!(
        "https://{host}.wikipedia.org/api/rest_v1/page/summary/{}",
        url::form_urlencoded::byte_serialize(slug.as_bytes()).collect::<String>()
    );
    let sum_resp = client.get(&sum_url).send().await.ok()?;
    if !sum_resp.status().is_success() {
        return None;
    }
    let sum: Value = sum_resp.json().await.ok()?;
    let extract = sum.get("extract").and_then(Value::as_str)?.trim();
    if extract.is_empty() {
        None
    } else {
        Some(extract.chars().take(700).collect())
    }
}

/// Fetches basic MusicBrainz recording tags/date (keyless & free).
pub async fn fetch_musicbrainz_info(artist: &str, title: &str) -> Option<String> {
    let client = build_client()?;
    let q = format!("recording:\"{title}\" AND artist:\"{artist}\"");
    let mut u = url::Url::parse("https://musicbrainz.org/ws/2/recording").ok()?;
    u.query_pairs_mut()
        .append_pair("query", &q)
        .append_pair("limit", "1")
        .append_pair("fmt", "json");
    let resp = client.get(u).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    let rec = json.get("recordings")?.as_array()?.first()?;
    let date = rec.get("first-release-date").and_then(Value::as_str);
    let tags: Vec<&str> = rec
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("name").and_then(Value::as_str))
                .take(5)
                .collect()
        })
        .unwrap_or_default();
    let mut parts = Vec::new();
    if let Some(d) = date {
        parts.push(format!("First released: {d}"));
    }
    if !tags.is_empty() {
        parts.push(format!("Tags: {}", tags.join(", ")));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub fn build_fallback_song_report(
    song: &Song,
    wiki: Option<&str>,
    mb: Option<&str>,
    lang: Lang,
) -> SongAiReport {
    let overview = if let Some(w) = wiki {
        w.to_string()
    } else if lang == Lang::Tr {
        format!(
            "{} tarafından seslendirilen '{}', sanatçının müzikal karakterini ve atmosferini öne çıkaran parçalardan biri.",
            song.artist, song.title
        )
    } else {
        format!(
            "'{}' by {} showcases the artist's signature sound and mood.",
            song.title, song.artist
        )
    };
    let significance = mb
        .map(str::to_string)
        .unwrap_or_else(|| {
            if lang == Lang::Tr {
                "Wikipedia ve MusicBrainz kaynaklarıyla oluşturuldu. Daha derin analiz için Ayarlar > Notava AI bölümünden Ollama, Gemini veya OpenAI uyumlu bir model seçebilirsin.".into()
            } else {
                "Grounded from Wikipedia & MusicBrainz. Configure Ollama, Gemini, or an OpenAI-compatible model in Settings > Notava AI for deeper synthesis.".into()
            }
        });
    SongAiReport {
        primary_genre: if lang == Lang::Tr {
            "Müzik".into()
        } else {
            "Music".into()
        },
        era: song
            .album_name
            .clone()
            .or_else(|| mb.and_then(|s| s.split(" · ").next().map(str::to_string))),
        mood_tags: vec![
            song.artist.clone(),
            if lang == Lang::Tr {
                "Keşif".into()
            } else {
                "Discovery".into()
            },
        ],
        overview,
        significance,
        musical_analysis: if lang == Lang::Tr {
            format!(
                "Süre: {} · Sanatçı: {}",
                song.duration_text.as_deref().unwrap_or("—"),
                song.artist
            )
        } else {
            format!(
                "Duration: {} · Artist: {}",
                song.duration_text.as_deref().unwrap_or("—"),
                song.artist
            )
        },
        lyrical_themes: None,
        source_label: "Keyless Grounding (Wikipedia / MusicBrainz)".into(),
    }
}

pub fn build_fallback_artist_report(
    artist: &ArtistPage,
    wiki: Option<&str>,
    lang: Lang,
) -> ArtistAiReport {
    let bio = wiki
        .map(str::to_string)
        .or_else(|| artist.description.clone())
        .unwrap_or_else(|| {
            if lang == Lang::Tr {
                format!("{} sanatçı profili.", artist.name)
            } else {
                format!("{} artist profile.", artist.name)
            }
        });
    let milestones: Vec<String> = artist
        .top_songs
        .iter()
        .take(4)
        .map(|s| s.title.clone())
        .collect();
    ArtistAiReport {
        primary_genre: if lang == Lang::Tr {
            "Sanatçı".into()
        } else {
            "Artist".into()
        },
        origin: None,
        active_years: None,
        overview: bio,
        musical_style: if lang == Lang::Tr {
            "Daha ayrıntılı müzikal analiz için Ayarlar'dan bir AI sağlayıcı bağlayabilirsin."
                .into()
        } else {
            "Connect an AI provider in Settings for a deeper stylistic breakdown.".into()
        },
        key_milestones: milestones,
        fun_facts: Vec::new(),
        source_label: "YouTube Music + Wikipedia".into(),
    }
}

pub fn build_fallback_dj(prompt: &str, seed_song: Option<&Song>, lang: Lang) -> AiDjResult {
    let cleaned = prompt.trim();
    let title = if let Some(s) = seed_song {
        if lang == Lang::Tr {
            format!("{} Esintili Miks", s.title)
        } else {
            format!("{} Inspired Mix", s.title)
        }
    } else if !cleaned.is_empty() {
        cleaned.chars().take(42).collect()
    } else if lang == Lang::Tr {
        "Günün Notava Miksi".into()
    } else {
        "Notava Daily Mix".into()
    };
    let tracks = if let Some(s) = seed_song {
        vec![AiDjTrackIdea {
            title: s.title.clone(),
            artist: s.artist.clone(),
            reason: if lang == Lang::Tr {
                "Başlangıç parçası".into()
            } else {
                "Seed track".into()
            },
        }]
    } else {
        Vec::new()
    };
    AiDjResult {
        session_title: title,
        curator_note: if lang == Lang::Tr {
            "Ücretsiz mod: İsteğin YouTube Music aramaları ve radyo algoritmasıyla eşleştirilecek. Ollama veya Gemini ekleyerek tam yapay zeka kürasyonunu açabilirsin.".into()
        } else {
            "Keyless mode: Your prompt will be resolved directly via YouTube Music search & radio. Add Ollama or Gemini in Settings for full LLM curation.".into()
        },
        mood_tags: cleaned
            .split_whitespace()
            .filter(|w| w.len() > 2)
            .take(3)
            .map(str::to_string)
            .collect(),
        tracks,
        source_label: "Notava Smart Fallback".into(),
    }
}
