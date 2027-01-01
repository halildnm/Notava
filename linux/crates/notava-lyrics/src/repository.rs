use crate::models::{LyricLine, LyricsProvider, LyricsResult};
use crate::parser::{
    clean_artist_for_search, clean_title_for_search, parse_lrc, parse_plain, parse_ttml,
};
use lru::LruCache;
use notava_core::innertube::parser as it_parser;
use notava_core::{InnertubeClient, Song};
use serde_json::Value;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LYRICS_CACHE_MAX: usize = 60;
const LYRICS_UA: &str = "Notava (https://github.com/halildnm/Notava)";

/// Concurrent multi-provider synced lyrics repository with LRU caching.
#[derive(Clone)]
pub struct LyricsRepository {
    http: reqwest::Client,
    innertube: InnertubeClient,
    cache: Arc<Mutex<LruCache<String, LyricsResult>>>,
}

impl LyricsRepository {
    pub fn new(innertube: InnertubeClient) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(6))
            .user_agent(LYRICS_UA)
            .build()
            .expect("lyrics HTTP client");
        Self {
            http,
            innertube,
            cache: Arc::new(Mutex::new(LruCache::new(
                NonZeroUsize::new(LYRICS_CACHE_MAX).expect("non-zero"),
            ))),
        }
    }

    pub fn cached(&self, video_id: &str) -> Option<LyricsResult> {
        self.cache.lock().ok()?.get(video_id).cloned()
    }

    pub async fn fetch(&self, song: &Song) -> Option<LyricsResult> {
        if let Some(hit) = self.cached(&song.video_id) {
            return Some(hit);
        }

        let title = clean_title_for_search(&song.title);
        let artist = clean_artist_for_search(&song.artist);
        let album = song.album_name.clone().unwrap_or_default();
        let dur_secs = song.duration_secs.unwrap_or(0);

        let (better, plus, lrclib, ytm) = tokio::join!(
            self.fetch_better_lyrics(&title, &artist, &album, dur_secs),
            self.fetch_lyrics_plus(&title, &artist, &album, dur_secs),
            self.fetch_lrclib(&title, &artist, dur_secs),
            self.fetch_youtube_music(&song.video_id),
        );

        let candidates = [better, plus, lrclib, ytm];
        let mut best_synced: Option<LyricsResult> = None;
        let mut best_plain: Option<LyricsResult> = None;

        for item in candidates.into_iter().flatten() {
            if item.word_synced {
                if let Ok(mut g) = self.cache.lock() {
                    g.put(song.video_id.clone(), item.clone());
                }
                return Some(item);
            }
            if item.synced && best_synced.is_none() {
                best_synced = Some(item);
            } else if best_plain.is_none() {
                best_plain = Some(item);
            }
        }

        let chosen = best_synced.or(best_plain)?;
        if let Ok(mut g) = self.cache.lock() {
            g.put(song.video_id.clone(), chosen.clone());
        }
        Some(chosen)
    }

    async fn fetch_better_lyrics(
        &self,
        title: &str,
        artist: &str,
        album: &str,
        duration_secs: u64,
    ) -> Option<LyricsResult> {
        let mut url = url::Url::parse("https://lyrics-api.boidu.dev/getLyrics").ok()?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("s", title);
            q.append_pair("a", artist);
            if duration_secs > 0 {
                q.append_pair("d", &duration_secs.to_string());
            }
            if !album.is_empty() {
                q.append_pair("al", album);
            }
        }
        let body: Value = self.http.get(url).send().await.ok()?.json().await.ok()?;
        let ttml = body.get("ttml").and_then(Value::as_str)?;
        let lines = parse_ttml(ttml);
        if lines.is_empty() {
            return None;
        }
        let word_synced = lines.iter().any(|l| !l.words.is_empty());
        Some(LyricsResult {
            provider: LyricsProvider::BetterLyrics,
            synced: true,
            word_synced,
            lines,
        })
    }

    async fn fetch_lyrics_plus(
        &self,
        title: &str,
        artist: &str,
        album: &str,
        duration_secs: u64,
    ) -> Option<LyricsResult> {
        for host in [
            "https://lyricsplus.binimum.org",
            "https://lyricsplus.atomix.one",
        ] {
            let mut url = match url::Url::parse(&format!("{host}/v2/lyrics/get")) {
                Ok(u) => u,
                Err(_) => continue,
            };
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("title", title);
                q.append_pair("artist", artist);
                if duration_secs > 0 {
                    q.append_pair("duration", &duration_secs.to_string());
                }
                if !album.is_empty() {
                    q.append_pair("album", album);
                }
            }
            let Ok(resp) = self.http.get(url).send().await else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(json) = resp.json::<Value>().await else {
                continue;
            };
            let Some(arr) = json.get("lyrics").and_then(Value::as_array) else {
                continue;
            };
            let mut lines = Vec::new();
            let mut has_words = false;
            for item in arr {
                let text = item
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if text.is_empty() {
                    continue;
                }
                let time_ms = item.get("time").and_then(Value::as_u64).unwrap_or(0);
                let dur = item.get("duration").and_then(Value::as_u64);
                let mut words = Vec::new();
                if let Some(syls) = item.get("syllabus").and_then(Value::as_array) {
                    for s in syls {
                        let wt = s.get("text").and_then(Value::as_str).unwrap_or("");
                        let wb = s.get("time").and_then(Value::as_u64).unwrap_or(time_ms);
                        let wd = s.get("duration").and_then(Value::as_u64).unwrap_or(200);
                        if !wt.is_empty() {
                            has_words = true;
                            words.push(crate::models::LyricWord {
                                start_ms: wb,
                                end_ms: wb + wd,
                                text: wt.to_string(),
                            });
                        }
                    }
                }
                lines.push(LyricLine {
                    time_ms,
                    end_ms: dur.map(|d| time_ms + d),
                    text: text.to_string(),
                    words,
                });
            }
            if !lines.is_empty() {
                let synced = lines.iter().any(|l| l.time_ms > 0);
                return Some(LyricsResult {
                    provider: LyricsProvider::LyricsPlus,
                    synced,
                    word_synced: has_words,
                    lines,
                });
            }
        }
        None
    }

    async fn fetch_lrclib(
        &self,
        title: &str,
        artist: &str,
        duration_secs: u64,
    ) -> Option<LyricsResult> {
        let mut get_url = url::Url::parse("https://lrclib.net/api/get").ok()?;
        {
            let mut q = get_url.query_pairs_mut();
            q.append_pair("track_name", title);
            q.append_pair("artist_name", artist);
            if duration_secs > 0 {
                q.append_pair("duration", &duration_secs.to_string());
            }
        }
        if let Ok(resp) = self.http.get(get_url).send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    if let Some(res) = extract_lrclib_result(&json) {
                        return Some(res);
                    }
                }
            }
        }

        let mut search_url = url::Url::parse("https://lrclib.net/api/search").ok()?;
        {
            let mut q = search_url.query_pairs_mut();
            q.append_pair("track_name", title);
            q.append_pair("artist_name", artist);
        }
        let arr: Vec<Value> = self
            .http
            .get(search_url)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()?;
        let best = arr
            .into_iter()
            .filter(|v| {
                v.get("syncedLyrics")
                    .and_then(Value::as_str)
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            })
            .min_by_key(|v| {
                let d = v
                    .get("duration")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
                    .round() as u64;
                if duration_secs == 0 {
                    0
                } else {
                    d.abs_diff(duration_secs)
                }
            })?;
        extract_lrclib_result(&best)
    }

    async fn fetch_youtube_music(&self, video_id: &str) -> Option<LyricsResult> {
        if !Song::is_valid_yt_id(video_id) {
            return None;
        }
        let next = self.innertube.next(video_id, None).await.ok()?;
        let (browse_id, params) = it_parser::parse_lyrics_endpoint(&next)?;
        let mobile = self
            .innertube
            .browse_mobile_android_music(&browse_id, params.as_deref())
            .await
            .ok();

        if let Some(ref json) = mobile {
            let timed_nodes = it_parser::collect_renderers(json, "timedLyricsModel");
            for node in timed_nodes {
                if let Some(arr) = node.get("lyricsData").and_then(Value::as_array) {
                    let mut lines = Vec::new();
                    for item in arr {
                        let text = item
                            .get("lyricLine")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim();
                        if text.is_empty() {
                            continue;
                        }
                        let start = item
                            .get("cueRange")
                            .and_then(|c| c.get("startTimeMilliseconds"))
                            .and_then(|v| {
                                v.as_str()
                                    .and_then(|s| s.parse::<u64>().ok())
                                    .or_else(|| v.as_u64())
                            })
                            .unwrap_or(0);
                        let end = item
                            .get("cueRange")
                            .and_then(|c| c.get("endTimeMilliseconds"))
                            .and_then(|v| {
                                v.as_str()
                                    .and_then(|s| s.parse::<u64>().ok())
                                    .or_else(|| v.as_u64())
                            });
                        lines.push(LyricLine {
                            time_ms: start,
                            end_ms: end,
                            text: text.to_string(),
                            words: Vec::new(),
                        });
                    }
                    if !lines.is_empty() {
                        return Some(LyricsResult {
                            provider: LyricsProvider::YouTubeMusic,
                            synced: true,
                            word_synced: false,
                            lines,
                        });
                    }
                }
            }
            for shelf in it_parser::collect_renderers(json, "musicDescriptionShelfRenderer") {
                let desc = it_parser::runs_text(shelf.get("description"));
                let lines = parse_plain(&desc);
                if !lines.is_empty() {
                    return Some(LyricsResult {
                        provider: LyricsProvider::YouTubeMusic,
                        synced: false,
                        word_synced: false,
                        lines,
                    });
                }
            }
        }
        None
    }
}

fn extract_lrclib_result(json: &Value) -> Option<LyricsResult> {
    if let Some(synced) = json.get("syncedLyrics").and_then(Value::as_str) {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            let word_synced = lines.iter().any(|l| !l.words.is_empty());
            return Some(LyricsResult {
                provider: LyricsProvider::LrcLib,
                synced: true,
                word_synced,
                lines,
            });
        }
    }
    if let Some(plain) = json.get("plainLyrics").and_then(Value::as_str) {
        let lines = parse_plain(plain);
        if !lines.is_empty() {
            return Some(LyricsResult {
                provider: LyricsProvider::LrcLib,
                synced: false,
                word_synced: false,
                lines,
            });
        }
    }
    None
}
