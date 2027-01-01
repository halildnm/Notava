use crate::i18n::Lang;
use crate::innertube::auth::{compute_sapisidhash, parse_visitor_data_from_sw_js};
use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MUSIC_BASE: &str = "https://music.youtube.com/youtubei/v1";
pub const MUSIC_ORIGIN: &str = "https://music.youtube.com";
pub const YOUTUBE_ORIGIN: &str = "https://www.youtube.com";
pub const WEB_REMIX_VERSION: &str = "1.20250101.01.00";
pub const ANDROID_MUSIC_VERSION: &str = "7.21.50";
pub const WEB_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

#[derive(Debug, Default)]
struct SessionState {
    visitor_data: Option<String>,
    client_version: Option<String>,
    cookie: Option<String>,
    page_id: Option<String>,
}

/// Async InnerTube HTTP client matching Android Notava's `Innertube.kt`.
#[derive(Clone)]
pub struct InnertubeClient {
    http: reqwest::Client,
    state: Arc<RwLock<SessionState>>,
    lang: Arc<RwLock<Lang>>,
}

impl InnertubeClient {
    pub fn new(lang: Lang) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .user_agent(WEB_USER_AGENT)
            .build()
            .context("failed to build InnerTube HTTP client")?;
        Ok(Self {
            http,
            state: Arc::new(RwLock::new(SessionState::default())),
            lang: Arc::new(RwLock::new(lang)),
        })
    }

    pub fn set_lang(&self, lang: Lang) {
        if let Ok(mut g) = self.lang.write() {
            *g = lang;
        }
    }

    pub fn lang(&self) -> Lang {
        self.lang.read().map(|g| *g).unwrap_or(Lang::En)
    }

    pub fn cookie_snapshot(&self) -> Option<String> {
        self.state.read().ok()?.cookie.clone()
    }

    pub fn set_cookie(&self, cookie: Option<String>) {
        if let Ok(mut g) = self.state.write() {
            g.cookie = cookie.filter(|c| !c.trim().is_empty());
        }
    }

    pub fn page_id_snapshot(&self) -> Option<String> {
        self.state.read().ok()?.page_id.clone()
    }

    pub fn set_page_id(&self, page_id: Option<String>) {
        if let Ok(mut g) = self.state.write() {
            g.page_id = page_id.filter(|p| !p.trim().is_empty());
        }
    }

    pub fn is_signed_in(&self) -> bool {
        self.cookie_snapshot()
            .as_deref()
            .map(|c| compute_sapisidhash(c, MUSIC_ORIGIN, 1).is_some())
            .unwrap_or(false)
    }

    pub async fn ensure_visitor_data(&self) -> Option<String> {
        if let Some(existing) = self.state.read().ok().and_then(|s| s.visitor_data.clone()) {
            return Some(existing);
        }
        let resp = self
            .http
            .get(format!("{YOUTUBE_ORIGIN}/sw.js_data"))
            .header("Accept-Language", self.lang().accept_language())
            .send()
            .await
            .ok()?;
        let body = resp.text().await.ok()?;
        let token = parse_visitor_data_from_sw_js(&body)?;
        if let Ok(mut s) = self.state.write() {
            s.visitor_data = Some(token.clone());
        }
        Some(token)
    }

    fn capture_visitor_data(&self, json: &Value) {
        if let Some(vd) = json
            .get("responseContext")
            .and_then(|rc| rc.get("visitorData"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            if let Ok(mut s) = self.state.write() {
                if s.visitor_data.is_none() {
                    s.visitor_data = Some(vd.to_string());
                }
            }
        }
    }

    fn base_context(&self, include_gl: bool) -> Value {
        let lang = self.lang();
        let (visitor_data, client_version) = self
            .state
            .read()
            .map(|s| (s.visitor_data.clone(), s.client_version.clone()))
            .unwrap_or_default();
        let version = client_version.unwrap_or_else(|| WEB_REMIX_VERSION.to_string());

        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": version,
            "hl": lang.hl(),
        });
        if include_gl {
            client["gl"] = json!(if lang == Lang::Tr { "TR" } else { "US" });
        }
        if let Some(vd) = visitor_data {
            client["visitorData"] = json!(vd);
        }
        json!({
            "client": client,
            "user": { "lockedSafetyMode": false },
            "request": { "useSsl": true },
        })
    }

    async fn post_music(
        &self,
        endpoint: &str,
        query: &[(&str, &str)],
        mut body: Value,
        anonymous: bool,
        include_gl: bool,
    ) -> Result<Value> {
        if !anonymous {
            let _ = self.ensure_visitor_data().await;
        }
        let lang = self.lang();
        let (client_version, visitor_data, cookie, page_id) = self
            .state
            .read()
            .map(|s| {
                (
                    s.client_version
                        .clone()
                        .unwrap_or_else(|| WEB_REMIX_VERSION.to_string()),
                    s.visitor_data.clone(),
                    if anonymous { None } else { s.cookie.clone() },
                    if anonymous { None } else { s.page_id.clone() },
                )
            })
            .unwrap_or_else(|_| (WEB_REMIX_VERSION.to_string(), None, None, None));

        body["context"] = self.base_context(include_gl);

        let mut url = url::Url::parse(&format!("{MUSIC_BASE}/{endpoint}"))?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("prettyPrint", "false");
            pairs.append_pair("hl", lang.hl());
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }

        let mut last_err = None;
        for attempt in 0..3 {
            let mut req = self
                .http
                .post(url.clone())
                .header("Content-Type", "application/json")
                .header("Accept-Language", lang.accept_language())
                .header("X-Origin", MUSIC_ORIGIN)
                .header("Origin", MUSIC_ORIGIN)
                .header("Referer", format!("{MUSIC_ORIGIN}/"))
                .header("X-YouTube-Client-Name", "67")
                .header("X-YouTube-Client-Version", &client_version)
                .json(&body);

            if let Some(vd) = &visitor_data {
                req = req.header("X-Goog-Visitor-Id", vd);
            }
            if let Some(cookie_val) = &cookie {
                req = req
                    .header("Cookie", cookie_val)
                    .header("X-Goog-AuthUser", "0");
                if let Some(pid) = &page_id {
                    req = req.header("X-Goog-PageId", pid);
                }
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if let Some(auth) = compute_sapisidhash(cookie_val, MUSIC_ORIGIN, ts) {
                    req = req.header("Authorization", auth);
                }
            }

            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if !status.is_success() {
                        let text = resp.text().await.unwrap_or_default();
                        let snippet: String = text.chars().take(200).collect();
                        return Err(anyhow!(
                            "InnerTube {endpoint} returned HTTP {status}: {snippet}"
                        ));
                    }
                    let parsed: Value = resp
                        .json()
                        .await
                        .with_context(|| format!("invalid JSON from InnerTube {endpoint}"))?;
                    self.capture_visitor_data(&parsed);
                    return Ok(parsed);
                }
                Err(e) => {
                    let retryable = e.is_connect() || e.is_request() && !e.is_timeout();
                    last_err = Some(e);
                    if !retryable || attempt == 2 {
                        break;
                    }
                    let delay_ms = if attempt == 0 { 500 } else { 1000 };
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
            }
        }
        Err(anyhow!(
            "InnerTube {endpoint} transport error: {}",
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "unknown".into())
        ))
    }

    pub async fn browse(&self, browse_id: &str, params: Option<&str>) -> Result<Value> {
        let mut body = json!({ "browseId": browse_id });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        self.post_music("browse", &[], body, false, true).await
    }

    pub async fn browse_continuation(&self, token: &str) -> Result<Value> {
        self.post_music(
            "browse",
            &[("ctoken", token), ("continuation", token), ("type", "next")],
            json!({ "continuation": token }),
            false,
            true,
        )
        .await
    }

    pub async fn account_menu(&self) -> Result<Value> {
        self.post_music("account/account_menu", &[], json!({}), false, false)
            .await
    }

    pub async fn like_video(&self, video_id: &str, like: bool) -> Result<Value> {
        let endpoint = if like { "like/like" } else { "like/removelike" };
        self.post_music(
            endpoint,
            &[],
            json!({ "target": { "videoId": video_id } }),
            false,
            false,
        )
        .await
    }

    pub async fn save_playlist(&self, playlist_id: &str, save: bool) -> Result<Value> {
        let endpoint = if save { "like/like" } else { "like/removelike" };
        let clean = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        self.post_music(
            endpoint,
            &[],
            json!({ "target": { "playlistId": clean } }),
            false,
            false,
        )
        .await
    }

    pub async fn subscribe_channel(&self, channel_id: &str, subscribe: bool) -> Result<Value> {
        let endpoint = if subscribe {
            "subscription/subscribe"
        } else {
            "subscription/unsubscribe"
        };
        self.post_music(
            endpoint,
            &[],
            json!({ "channelIds": [channel_id] }),
            false,
            false,
        )
        .await
    }

    pub async fn create_playlist(
        &self,
        title: &str,
        description: &str,
        video_ids: &[String],
    ) -> Result<Value> {
        let mut body = json!({
            "title": title,
            "description": description,
            "privacyStatus": "PRIVATE",
        });
        if !video_ids.is_empty() {
            body["videoIds"] = json!(video_ids);
        }
        self.post_music("playlist/create", &[], body, false, false)
            .await
    }

    pub async fn add_to_playlist(&self, playlist_id: &str, video_ids: &[String]) -> Result<Value> {
        let clean = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let actions: Vec<Value> = video_ids
            .iter()
            .map(|id| json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": id }))
            .collect();
        self.post_music(
            "browse/edit_playlist",
            &[],
            json!({ "playlistId": clean, "actions": actions }),
            false,
            false,
        )
        .await
    }

    pub async fn remove_from_playlist(
        &self,
        playlist_id: &str,
        video_id: &str,
        set_video_id: &str,
    ) -> Result<Value> {
        let clean = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        self.post_music(
            "browse/edit_playlist",
            &[],
            json!({
                "playlistId": clean,
                "actions": [{
                    "action": "ACTION_REMOVE_VIDEO",
                    "removedVideoId": video_id,
                    "setVideoId": set_video_id
                }]
            }),
            false,
            false,
        )
        .await
    }

    /// Anonymous search so lookups do not pollute account history or geo-skew non-zh results.
    pub async fn search(&self, query: &str, params: Option<&str>) -> Result<Value> {
        let mut body = json!({ "query": query });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        self.post_music("search", &[], body, true, false).await
    }

    pub async fn search_suggestions(&self, input: &str) -> Result<Value> {
        self.post_music(
            "music/get_search_suggestions",
            &[],
            json!({ "input": input }),
            false,
            true,
        )
        .await
    }

    pub async fn next(&self, video_id: &str, playlist_id: Option<&str>) -> Result<Value> {
        let mut body = json!({
            "videoId": video_id,
            "isAudioOnly": true,
        });
        if let Some(pl) = playlist_id {
            body["playlistId"] = json!(pl);
        }
        self.post_music("next", &[], body, false, true).await
    }

    /// Anonymous `ANDROID_MUSIC` browse used exclusively for YouTube Music timed lyrics.
    pub async fn browse_mobile_android_music(
        &self,
        browse_id: &str,
        params: Option<&str>,
    ) -> Result<Value> {
        let lang = self.lang();
        let mut body = json!({
            "browseId": browse_id,
            "context": {
                "client": {
                    "clientName": "ANDROID_MUSIC",
                    "clientVersion": ANDROID_MUSIC_VERSION,
                    "hl": lang.hl(),
                    "gl": if lang == Lang::Tr { "TR" } else { "US" },
                }
            }
        });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        let resp = self
            .http
            .post(format!(
                "{MUSIC_BASE}/browse?prettyPrint=false&hl={}",
                lang.hl()
            ))
            .header("Content-Type", "application/json")
            .header("X-YouTube-Client-Name", "21")
            .header("X-YouTube-Client-Version", ANDROID_MUSIC_VERSION)
            .header("Origin", MUSIC_ORIGIN)
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "ANDROID_MUSIC browse failed with HTTP {}",
                resp.status()
            ));
        }
        Ok(resp.json().await?)
    }
}
