use crate::innertube::auth::parse_visitor_data_from_sw_js;
use crate::innertube::client::YOUTUBE_ORIGIN;
use lru::LruCache;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::process::Command;
use tracing::{debug, warn};

const URL_CACHE_MAX: usize = 128;
const URL_TTL: Duration = Duration::from_secs(2 * 60 * 60);
const YTDLP_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_CANDIDATES: usize = 6;
const FORMAT_SELECTOR: &str =
    "bestaudio[protocol=https][ext=webm]/bestaudio[protocol=https][ext=m4a]/bestaudio[ext=webm]/bestaudio[ext=m4a]/bestaudio/best[acodec!=none]";

#[derive(Debug, Error)]
pub enum StreamResolveError {
    #[error("yt-dlp not found. Fedora: sudo dnf install yt-dlp | Arch: sudo pacman -S yt-dlp | Debian/Ubuntu: sudo apt install yt-dlp")]
    YtDlpMissing,
    #[error("yt-dlp failed: {0}")]
    ProcessFailed(String),
    #[error("yt-dlp returned no playable audio URL")]
    EmptyOutput,
}

/// A resolved, probed audio stream together with the exact HTTP identity
/// required by `googlevideo.com` so playback does not hit HTTP 403.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedStream {
    pub url: String,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub headers: Vec<(String, String)>,
    pub is_hls: bool,
    pub force_ipv4: bool,
    pub source: String,
}

#[derive(Clone)]
struct CachedStream {
    stream: ResolvedStream,
    expires_at: Instant,
}

#[derive(Debug, Clone, Copy)]
struct Strategy {
    label: &'static str,
    extractor_args: Option<&'static str>,
    force_ipv4: bool,
    native_innertube: bool,
}

const STRATEGIES: &[Strategy] = &[
    Strategy {
        label: "yt-dlp(default,ipv4)",
        extractor_args: None,
        force_ipv4: true,
        native_innertube: false,
    },
    Strategy {
        label: "yt-dlp(tv_samsung+visionos+web_embedded,ipv4)",
        extractor_args: Some("youtube:player_client=tv_samsung,visionos,web_embedded"),
        force_ipv4: true,
        native_innertube: false,
    },
    Strategy {
        label: "yt-dlp(default,-android_vr,ipv4)",
        extractor_args: Some("youtube:player_client=default,-android_vr"),
        force_ipv4: true,
        native_innertube: false,
    },
    Strategy {
        label: "yt-dlp(tv+web_safari+ios_producer,ipv4)",
        extractor_args: Some("youtube:player_client=tv,web_safari,ios_producer"),
        force_ipv4: true,
        native_innertube: false,
    },
    Strategy {
        label: "yt-dlp(default,auto-ip)",
        extractor_args: None,
        force_ipv4: false,
        native_innertube: false,
    },
    Strategy {
        label: "innertube(direct)",
        extractor_args: None,
        force_ipv4: true,
        native_innertube: true,
    },
];

/// Checks if a `yt-dlp` version string (`YYYY.MM.DD`) is older than ~180 days.
pub fn is_ytdlp_version_outdated(version: &str) -> bool {
    let parts: Vec<&str> = version.trim().split('.').collect();
    if parts.len() < 3 {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        parts[0].parse::<i64>(),
        parts[1].parse::<i64>(),
        parts[2].parse::<i64>(),
    ) else {
        return false;
    };
    let approx_days = y * 365 + m * 30 + d;
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|dur| dur.as_secs() as i64)
        .unwrap_or(0);
    // Approximate current date in days since year 0
    let now_days = 1970 * 365 + (now_secs / 86_400);
    (now_days - approx_days) > 180
}

fn is_permanent_ytdlp_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("video unavailable")
        || lower.contains("private video")
        || lower.contains("this video is not available")
        || lower.contains("has been removed by the uploader")
        || lower.contains("account associated with this video has been terminated")
        || lower.contains("copyright claim")
}

/// Resolves YouTube Music audio streams via `yt-dlp --dump-single-json` with
/// multi-client fallbacks, native InnerTube fallback, optional cookie passthrough,
/// and live HTTP probing. Successful streams are cached in memory for 2 hours.
#[derive(Clone)]
pub struct YtDlpResolver {
    cache: Arc<Mutex<LruCache<String, CachedStream>>>,
    http_default: reqwest::Client,
    http_ipv4: reqwest::Client,
    preferred_strategy: Arc<Mutex<usize>>,
    visitor_data: Arc<Mutex<Option<String>>>,
    cookie_header: Arc<Mutex<Option<String>>>,
}

impl Default for YtDlpResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl YtDlpResolver {
    pub fn new() -> Self {
        let http_default = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let http_ipv4 = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(12))
            .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
            .build()
            .unwrap_or_else(|_| http_default.clone());

        Self {
            cache: Arc::new(Mutex::new(LruCache::new(
                NonZeroUsize::new(URL_CACHE_MAX).expect("non-zero"),
            ))),
            http_default,
            http_ipv4,
            preferred_strategy: Arc::new(Mutex::new(0)),
            visitor_data: Arc::new(Mutex::new(None)),
            cookie_header: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_cookie_header(&self, cookie: Option<String>) {
        if let Ok(mut g) = self.cookie_header.lock() {
            *g = cookie.filter(|c| !c.trim().is_empty());
        }
        if let Ok(mut cache) = self.cache.lock() {
            cache.clear();
        }
    }

    /// Returns the installed `yt-dlp` version string, or `YtDlpMissing`.
    pub async fn check_available() -> Result<String, StreamResolveError> {
        let output = Command::new("yt-dlp")
            .arg("--version")
            .output()
            .await
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    StreamResolveError::YtDlpMissing
                } else {
                    StreamResolveError::ProcessFailed(e.to_string())
                }
            })?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(StreamResolveError::ProcessFailed(err));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Detects an installed JS runtime (`deno`, `node`, `bun`) for diagnostics.
    pub async fn detect_js_runtime() -> Option<String> {
        for bin in ["deno", "node", "bun"] {
            if let Ok(output) = Command::new(bin).arg("--version").output().await {
                if output.status.success() {
                    let ver = String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if ver.is_empty() {
                        return Some(bin.to_string());
                    }
                    return Some(format!("{bin} {ver}"));
                }
            }
        }
        None
    }

    /// Resolves and probes a playable audio stream URL (thin wrapper over `resolve_audio_stream`).
    pub async fn resolve_audio_url(&self, video_id: &str) -> Result<String, StreamResolveError> {
        self.resolve_audio_stream(video_id).await.map(|s| s.url)
    }

    /// Resolves and probes a playable audio stream with matching HTTP headers.
    pub async fn resolve_audio_stream(
        &self,
        video_id: &str,
    ) -> Result<ResolvedStream, StreamResolveError> {
        self.resolve_audio_stream_excluding(video_id, None).await
    }

    /// Resolves and probes a playable audio stream while skipping `excluded_url`
    /// (used when retrying after a mid-playback `libmpv` error).
    pub async fn resolve_audio_stream_excluding(
        &self,
        video_id: &str,
        excluded_url: Option<&str>,
    ) -> Result<ResolvedStream, StreamResolveError> {
        if let Ok(mut guard) = self.cache.lock() {
            if let Some(entry) = guard.get(video_id) {
                if Instant::now() < entry.expires_at
                    && excluded_url != Some(entry.stream.url.as_str())
                {
                    return Ok(entry.stream.clone());
                }
            }
        }

        let start_idx = self
            .preferred_strategy
            .lock()
            .map(|g| *g % STRATEGIES.len())
            .unwrap_or(0);

        let mut ytdlp_missing = false;
        let mut last_error: Option<String> = None;

        for offset in 0..STRATEGIES.len() {
            let idx = (start_idx + offset) % STRATEGIES.len();
            let strategy = STRATEGIES[idx];

            if ytdlp_missing && !strategy.native_innertube {
                continue;
            }

            let candidates = if strategy.native_innertube {
                match self.fetch_native_innertube_candidates(video_id).await {
                    Ok(c) => c,
                    Err(e) => {
                        debug!("{} failed for {video_id}: {e}", strategy.label);
                        last_error = Some(e);
                        continue;
                    }
                }
            } else {
                match self.run_ytdlp_strategy(video_id, strategy).await {
                    Ok(c) => c,
                    Err(StreamResolveError::YtDlpMissing) => {
                        ytdlp_missing = true;
                        continue;
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        debug!("{} failed for {video_id}: {msg}", strategy.label);
                        if is_permanent_ytdlp_error(&msg) {
                            return Err(StreamResolveError::ProcessFailed(msg));
                        }
                        last_error = Some(msg);
                        continue;
                    }
                }
            };

            if candidates.is_empty() {
                last_error = Some(format!("{}: no playable audio formats", strategy.label));
                continue;
            }

            for candidate in candidates {
                if excluded_url == Some(candidate.url.as_str()) {
                    continue;
                }
                match self.probe_stream(&candidate).await {
                    Ok(()) => {
                        debug!(
                            "Resolved {video_id} via {} (hls={}, ipv4={})",
                            candidate.source, candidate.is_hls, candidate.force_ipv4
                        );
                        if let Ok(mut pref) = self.preferred_strategy.lock() {
                            *pref = idx;
                        }
                        if let Ok(mut guard) = self.cache.lock() {
                            guard.put(
                                video_id.to_string(),
                                CachedStream {
                                    stream: candidate.clone(),
                                    expires_at: Instant::now() + URL_TTL,
                                },
                            );
                        }
                        return Ok(candidate);
                    }
                    Err(probe_err) => {
                        warn!(
                            "Probe rejected {} for {video_id}: {probe_err}",
                            candidate.source
                        );
                        last_error = Some(probe_err);
                    }
                }
            }
        }

        if ytdlp_missing {
            return Err(StreamResolveError::YtDlpMissing);
        }

        let detail = last_error.unwrap_or_else(|| "no playable audio stream found".to_string());
        let hinted = if detail.contains("403") {
            format!("{detail} (try updating yt-dlp / installing deno or nodejs)")
        } else {
            detail
        };
        Err(StreamResolveError::ProcessFailed(hinted))
    }

    pub fn invalidate(&self, video_id: &str) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.pop(video_id);
        }
    }

    async fn run_ytdlp_strategy(
        &self,
        video_id: &str,
        strategy: Strategy,
    ) -> Result<Vec<ResolvedStream>, StreamResolveError> {
        let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
        let mut cmd = Command::new("yt-dlp");
        cmd.kill_on_drop(true);
        if strategy.force_ipv4 {
            cmd.arg("-4");
        }
        cmd.args([
            "-f",
            FORMAT_SELECTOR,
            "--dump-single-json",
            "--no-playlist",
            "--no-warnings",
            "--socket-timeout",
            "15",
        ]);
        if let Some(ext_args) = strategy.extractor_args {
            cmd.args(["--extractor-args", ext_args]);
        }
        let cookie_tmp = self
            .cookie_header
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .and_then(|hdr| write_temp_netscape_cookies(&hdr));
        if let Some(ref cpath) = cookie_tmp {
            cmd.args(["--cookies", &cpath.to_string_lossy()]);
        }
        cmd.arg(&watch_url);

        let output_res = tokio::time::timeout(YTDLP_TIMEOUT, cmd.output()).await;
        if let Some(cpath) = cookie_tmp {
            let _ = std::fs::remove_file(cpath);
        }
        let output = output_res
            .map_err(|_| {
                StreamResolveError::ProcessFailed(format!("{} timed out", strategy.label))
            })?
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    StreamResolveError::YtDlpMissing
                } else {
                    StreamResolveError::ProcessFailed(e.to_string())
                }
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(StreamResolveError::ProcessFailed(if stderr.is_empty() {
                format!("{} exited with {}", strategy.label, output.status)
            } else {
                compact_line(&stderr, 220)
            }));
        }

        let json: Value = serde_json::from_slice(&output.stdout).map_err(|e| {
            StreamResolveError::ProcessFailed(format!(
                "invalid yt-dlp JSON ({}): {e}",
                strategy.label
            ))
        })?;

        let candidates = extract_candidates_from_json(&json, strategy.force_ipv4, strategy.label);
        if candidates.is_empty() {
            return Err(StreamResolveError::EmptyOutput);
        }
        Ok(candidates)
    }

    fn client_for(&self, force_ipv4: bool) -> &reqwest::Client {
        if force_ipv4 {
            &self.http_ipv4
        } else {
            &self.http_default
        }
    }

    async fn probe_stream(&self, stream: &ResolvedStream) -> Result<(), String> {
        let client = self.client_for(stream.force_ipv4);
        if stream.is_hls {
            let resp = apply_stream_headers(client.get(&stream.url), stream)
                .send()
                .await
                .map_err(|e| format!("HLS manifest error: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("HLS manifest HTTP {}", resp.status()));
            }
            let body = resp
                .text()
                .await
                .map_err(|e| format!("HLS manifest read failed: {e}"))?;
            if !body.trim_start().starts_with("#EXTM3U") {
                return Err("HLS manifest missing #EXTM3U header".to_string());
            }

            let media_playlist =
                if body.contains("#EXT-X-MEDIA") || body.contains("#EXT-X-STREAM-INF") {
                    let Some(sub_url) = pick_hls_audio_playlist_url(&body) else {
                        return Err("HLS master playlist had no audio/variant URL".to_string());
                    };
                    let sub_resp = apply_stream_headers(client.get(&sub_url), stream)
                        .send()
                        .await
                        .map_err(|e| format!("HLS sub-playlist error: {e}"))?;
                    if !sub_resp.status().is_success() {
                        return Err(format!("HLS sub-playlist HTTP {}", sub_resp.status()));
                    }
                    let sub_body = sub_resp
                        .text()
                        .await
                        .map_err(|e| format!("HLS sub-playlist read failed: {e}"))?;
                    if !sub_body.trim_start().starts_with("#EXTM3U") {
                        return Err("HLS sub-playlist missing #EXTM3U header".to_string());
                    }
                    sub_body
                } else {
                    body
                };

            let Some(seg_url) = first_hls_segment_url(&media_playlist) else {
                return Err("HLS playlist had no media segment URL".to_string());
            };
            let mut seg_resp = apply_stream_headers(client.get(&seg_url), stream)
                .send()
                .await
                .map_err(|e| format!("HLS segment error: {e}"))?;
            let status = seg_resp.status();
            if status != reqwest::StatusCode::OK && status != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(format!("HLS segment HTTP {status}"));
            }
            match seg_resp.chunk().await {
                Ok(Some(chunk)) if !chunk.is_empty() => Ok(()),
                Ok(_) => Err("HLS segment returned empty body".to_string()),
                Err(e) => Err(format!("HLS segment body read failed: {e}")),
            }
        } else {
            let mut resp = apply_stream_headers(client.get(&stream.url), stream)
                .header("Range", "bytes=0-2047")
                .header("Accept-Encoding", "identity")
                .send()
                .await
                .map_err(|e| format!("stream probe error: {e}"))?;
            let status = resp.status();
            if status != reqwest::StatusCode::OK && status != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(format!("HTTP {status} from {}", stream.source));
            }
            match resp.chunk().await {
                Ok(Some(chunk)) if !chunk.is_empty() => Ok(()),
                Ok(_) => Err(format!("empty stream body from {}", stream.source)),
                Err(e) => Err(format!("stream body read failed: {e}")),
            }
        }
    }

    async fn ensure_visitor_data(&self) -> Option<String> {
        if let Ok(g) = self.visitor_data.lock() {
            if let Some(ref existing) = *g {
                return Some(existing.clone());
            }
        }
        let resp = self
            .http_ipv4
            .get(format!("{YOUTUBE_ORIGIN}/sw.js_data"))
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            )
            .send()
            .await
            .ok()?;
        let body = resp.text().await.ok()?;
        let vd = parse_visitor_data_from_sw_js(&body)?;
        if let Ok(mut g) = self.visitor_data.lock() {
            *g = Some(vd.clone());
        }
        Some(vd)
    }

    async fn fetch_native_innertube_candidates(
        &self,
        video_id: &str,
    ) -> Result<Vec<ResolvedStream>, String> {
        let vd = self.ensure_visitor_data().await;
        let clients = [
            (
                "VISIONOS",
                "101",
                "1.02",
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
                json!({
                    "clientName": "VISIONOS",
                    "clientVersion": "1.02",
                    "deviceMake": "Apple",
                    "deviceModel": "RealityDevice17,1",
                    "osName": "visionOS",
                    "osVersion": "26.5.23O471",
                    "hl": "en",
                    "gl": "US",
                }),
            ),
            (
                "IOS_PRODUCER",
                "92",
                "0.147.945",
                "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
                json!({
                    "clientName": "IOS_PRODUCER",
                    "clientVersion": "0.147.945",
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "18.3.2.22D82",
                    "hl": "en",
                    "gl": "US",
                }),
            ),
        ];

        let mut out = Vec::new();
        let mut last_err = None;
        for (name, client_id, version, ua, mut client_ctx) in clients {
            if let Some(ref visitor) = vd {
                client_ctx["visitorData"] = json!(visitor);
            }
            let payload = json!({
                "videoId": video_id,
                "contentCheckOk": true,
                "racyCheckOk": true,
                "context": { "client": client_ctx },
            });
            let mut req = self
                .http_ipv4
                .post(format!(
                    "{YOUTUBE_ORIGIN}/youtubei/v1/player?prettyPrint=false"
                ))
                .header("Content-Type", "application/json")
                .header("User-Agent", ua)
                .header("X-YouTube-Client-Name", client_id)
                .header("X-YouTube-Client-Version", version)
                .json(&payload);
            if let Some(ref visitor) = vd {
                req = req.header("X-Goog-Visitor-Id", visitor);
            }

            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(json) = resp.json::<Value>().await {
                        let source = format!("innertube({name})");
                        let mut found = extract_innertube_player_candidates(&json, ua, &source);
                        out.append(&mut found);
                    }
                }
                Ok(resp) => {
                    last_err = Some(format!("InnerTube {name} HTTP {}", resp.status()));
                }
                Err(e) => {
                    last_err = Some(format!("InnerTube {name} error: {e}"));
                }
            }
        }

        if out.is_empty() {
            return Err(
                last_err.unwrap_or_else(|| "InnerTube returned no direct audio streams".into())
            );
        }
        Ok(out)
    }
}

fn apply_stream_headers(
    mut req: reqwest::RequestBuilder,
    stream: &ResolvedStream,
) -> reqwest::RequestBuilder {
    if let Some(ref ua) = stream.user_agent {
        req = req.header("User-Agent", ua);
    }
    if let Some(ref referer) = stream.referrer {
        req = req.header("Referer", referer);
    }
    for (k, v) in &stream.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    req
}

#[derive(Debug)]
struct RankedCandidate {
    tier: u8,
    bitrate: f64,
    client_hint: String,
    stream: ResolvedStream,
}

/// Extracts, ranks, and deduplicates playable stream candidates from `yt-dlp --dump-single-json`.
pub fn extract_candidates_from_json(
    root: &Value,
    force_ipv4: bool,
    source: &str,
) -> Vec<ResolvedStream> {
    let mut ranked: Vec<RankedCandidate> = Vec::new();

    if let Some(cand) = candidate_from_format(root, root, force_ipv4, source, true) {
        ranked.push(cand);
    }
    if let Some(req_formats) = root.get("requested_formats").and_then(Value::as_array) {
        // Prefer audio-only requested format first
        for fmt in req_formats {
            if is_audio_only(fmt) {
                if let Some(cand) = candidate_from_format(fmt, root, force_ipv4, source, false) {
                    ranked.push(cand);
                }
            }
        }
        for fmt in req_formats {
            if !is_audio_only(fmt) {
                if let Some(cand) = candidate_from_format(fmt, root, force_ipv4, source, false) {
                    ranked.push(cand);
                }
            }
        }
    }
    if let Some(formats) = root.get("formats").and_then(Value::as_array) {
        for fmt in formats {
            if let Some(cand) = candidate_from_format(fmt, root, force_ipv4, source, false) {
                ranked.push(cand);
            }
        }
    }

    // Sort by preference tier ascending, then bitrate descending.
    ranked.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then_with(|| b.bitrate.total_cmp(&a.bitrate))
    });

    // Deduplicate by URL and maximize diversity across client (`c=`) / protocol pairs first.
    let mut seen_urls = HashSet::new();
    let mut seen_buckets = HashSet::new();
    let mut selected = Vec::new();
    let mut overflow = Vec::new();

    for cand in ranked {
        if !seen_urls.insert(cand.stream.url.clone()) {
            continue;
        }
        let bucket = (cand.client_hint, cand.stream.is_hls);
        if seen_buckets.insert(bucket) {
            selected.push(cand.stream);
            if selected.len() >= MAX_CANDIDATES {
                break;
            }
        } else {
            overflow.push(cand.stream);
        }
    }

    for stream in overflow {
        if selected.len() >= MAX_CANDIDATES {
            break;
        }
        selected.push(stream);
    }

    selected
}

fn extract_innertube_player_candidates(
    root: &Value,
    user_agent: &str,
    source: &str,
) -> Vec<ResolvedStream> {
    let mut ranked = Vec::new();
    let sd = match root.get("streamingData") {
        Some(s) => s,
        None => return Vec::new(),
    };

    if let Some(af) = sd.get("adaptiveFormats").and_then(Value::as_array) {
        for fmt in af {
            let mime = fmt.get("mimeType").and_then(Value::as_str).unwrap_or("");
            if !mime.starts_with("audio/") {
                continue;
            }
            let Some(url) = fmt.get("url").and_then(Value::as_str) else {
                continue;
            };
            if !is_http_url(url) {
                continue;
            }
            let is_hls = url_looks_hls(url);
            let tier = if is_hls {
                3
            } else if mime.contains("webm") || mime.contains("opus") {
                0
            } else if mime.contains("mp4") {
                1
            } else {
                2
            };
            let bitrate = fmt.get("bitrate").and_then(Value::as_f64).unwrap_or(0.0);
            ranked.push(RankedCandidate {
                tier,
                bitrate,
                client_hint: extract_client_param(url),
                stream: ResolvedStream {
                    url: url.to_string(),
                    user_agent: Some(user_agent.to_string()),
                    referrer: None,
                    headers: Vec::new(),
                    is_hls,
                    force_ipv4: true,
                    source: source.to_string(),
                },
            });
        }
    }

    ranked.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then_with(|| b.bitrate.total_cmp(&a.bitrate))
    });

    let mut out: Vec<ResolvedStream> = ranked.into_iter().map(|c| c.stream).collect();

    if let Some(hls_url) = sd
        .get("hlsManifestUrl")
        .and_then(Value::as_str)
        .filter(|u| is_http_url(u))
    {
        out.push(ResolvedStream {
            url: hls_url.to_string(),
            user_agent: Some(user_agent.to_string()),
            referrer: None,
            headers: Vec::new(),
            is_hls: true,
            force_ipv4: true,
            source: format!("{source}-hls"),
        });
    }

    out.truncate(MAX_CANDIDATES);
    out
}

fn candidate_from_format(
    fmt: &Value,
    root: &Value,
    force_ipv4: bool,
    source: &str,
    allow_missing_acodec: bool,
) -> Option<ResolvedStreamCandidate> {
    let url = fmt.get("url").and_then(Value::as_str)?;
    if !is_http_url(url) {
        return None;
    }
    let protocol = fmt
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = fmt
        .get("ext")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if protocol == "mhtml" || ext == "mhtml" {
        return None;
    }

    let acodec = fmt.get("acodec").and_then(Value::as_str);
    if acodec == Some("none") {
        return None;
    }
    if acodec.is_none() && !allow_missing_acodec && !is_known_audio_ext(&ext) {
        return None;
    }

    let is_hls = protocol.contains("m3u8") || url_looks_hls(url);
    let audio_only = is_audio_only(fmt);

    let tier = if audio_only {
        if is_hls {
            3
        } else if ext == "webm"
            || ext == "opus"
            || acodec
                .map(|c| c.to_ascii_lowercase().contains("opus"))
                .unwrap_or(false)
        {
            0
        } else if ext == "m4a" || ext == "mp4" {
            1
        } else {
            2
        }
    } else if !is_hls {
        4
    } else {
        5
    };

    let bitrate = fmt
        .get("abr")
        .and_then(Value::as_f64)
        .or_else(|| fmt.get("tbr").and_then(Value::as_f64))
        .unwrap_or(0.0);

    let (user_agent, referrer, headers) = extract_headers(fmt, root);
    let fmt_id = fmt
        .get("format_id")
        .and_then(Value::as_str)
        .unwrap_or("auto");

    Some(RankedCandidate {
        tier,
        bitrate,
        client_hint: extract_client_param(url),
        stream: ResolvedStream {
            url: url.to_string(),
            user_agent,
            referrer,
            headers,
            is_hls,
            force_ipv4,
            source: format!("{source}#{fmt_id}"),
        },
    })
}

type ResolvedStreamCandidate = RankedCandidate;

fn is_audio_only(fmt: &Value) -> bool {
    let vcodec = fmt.get("vcodec").and_then(Value::as_str);
    let acodec = fmt.get("acodec").and_then(Value::as_str);
    let ext = fmt
        .get("ext")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    (vcodec == Some("none") || (vcodec.is_none() && is_known_audio_ext(&ext)))
        && acodec != Some("none")
}

fn is_known_audio_ext(ext: &str) -> bool {
    matches!(
        ext,
        "webm" | "opus" | "m4a" | "mp3" | "ogg" | "flac" | "aac"
    )
}

fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

fn url_looks_hls(url: &str) -> bool {
    url.contains(".m3u8") || url.contains("/hls_playlist/")
}

fn extract_headers(
    fmt: &Value,
    root: &Value,
) -> (Option<String>, Option<String>, Vec<(String, String)>) {
    let header_obj = fmt
        .get("http_headers")
        .and_then(Value::as_object)
        .or_else(|| root.get("http_headers").and_then(Value::as_object));

    let mut user_agent: Option<String> = None;
    let mut referrer: Option<String> = None;
    let mut has_cookie = false;
    let mut extras = Vec::new();

    if let Some(map) = header_obj {
        for (k, v) in map {
            let Some(val) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            if k.eq_ignore_ascii_case("user-agent") {
                user_agent = Some(val.to_string());
            } else if k.eq_ignore_ascii_case("referer") {
                referrer = Some(val.to_string());
            } else if k.eq_ignore_ascii_case("host")
                || k.eq_ignore_ascii_case("range")
                || k.eq_ignore_ascii_case("content-length")
            {
                continue;
            } else {
                if k.eq_ignore_ascii_case("cookie") {
                    has_cookie = true;
                }
                extras.push((k.clone(), val.to_string()));
            }
        }
    }

    if !has_cookie {
        if let Some(cookie) = fmt
            .get("cookies")
            .and_then(Value::as_str)
            .or_else(|| root.get("cookies").and_then(Value::as_str))
            .map(str::trim)
            .filter(|c| !c.is_empty() && c.contains('=') && !c.contains('\t'))
        {
            extras.push(("Cookie".to_string(), cookie.to_string()));
        }
    }

    (user_agent, referrer, extras)
}

fn extract_client_param(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "c")
                .map(|(_, v)| v.into_owned())
        })
        .unwrap_or_default()
}

fn pick_hls_audio_playlist_url(master: &str) -> Option<String> {
    let mut audio_uris = Vec::new();
    for line in master.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("#EXT-X-MEDIA:") && trimmed.contains("TYPE=AUDIO") {
            if let Some(pos) = trimmed.find("URI=\"") {
                let rest = &trimmed[pos + 5..];
                if let Some(end) = rest.find('"') {
                    let uri = &rest[..end];
                    if is_http_url(uri) {
                        audio_uris.push(uri.to_string());
                    }
                }
            }
        }
    }
    if let Some(last) = audio_uris.pop() {
        return Some(last);
    }
    master
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && is_http_url(l))
        .map(str::to_string)
}

fn first_hls_segment_url(playlist: &str) -> Option<String> {
    playlist
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && is_http_url(l))
        .map(str::to_string)
}

fn compact_line(text: &str, max_len: usize) -> String {
    let single = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(text)
        .trim();
    if single.chars().count() <= max_len {
        single.to_string()
    } else {
        let truncated: String = single.chars().take(max_len).collect();
        format!("{truncated}…")
    }
}

fn write_temp_netscape_cookies(cookie_header: &str) -> Option<std::path::PathBuf> {
    let pairs = crate::innertube::auth::parse_cookie_map(cookie_header);
    if pairs.is_empty() {
        return None;
    }
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for (k, v) in pairs {
        if k.is_empty() || v.is_empty() || k.contains('\t') || v.contains('\t') {
            continue;
        }
        out.push_str(&format!(
            ".youtube.com\tTRUE\t/\tTRUE\t1893456000\t{k}\t{v}\n"
        ));
        out.push_str(&format!(
            ".google.com\tTRUE\t/\tTRUE\t1893456000\t{k}\t{v}\n"
        ));
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path =
        std::env::temp_dir().join(format!("notava-ytdlp-{}-{nonce}.txt", std::process::id()));
    std::fs::write(&path, out.as_bytes()).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_ranks_direct_audio_before_hls_and_muxed() {
        let sample = json!({
            "http_headers": {
                "User-Agent": "RootUA/1.0",
                "Accept-Language": "en-US,en;q=0.9"
            },
            "formats": [
                {
                    "format_id": "sb0",
                    "ext": "mhtml",
                    "protocol": "mhtml",
                    "acodec": "none",
                    "url": "https://i.ytimg.com/storyboard.mhtml"
                },
                {
                    "format_id": "18",
                    "ext": "mp4",
                    "protocol": "https",
                    "vcodec": "avc1",
                    "acodec": "mp4a.40.2",
                    "tbr": 400.0,
                    "url": "https://rr1.googlevideo.com/videoplayback?c=ANDROID&itag=18"
                },
                {
                    "format_id": "234",
                    "ext": "mp4",
                    "protocol": "m3u8_native",
                    "vcodec": "none",
                    "acodec": "mp4a.40.2",
                    "abr": 130.0,
                    "url": "https://manifest.googlevideo.com/api/manifest/hls_playlist/itag/234/index.m3u8"
                },
                {
                    "format_id": "140",
                    "ext": "m4a",
                    "protocol": "https",
                    "vcodec": "none",
                    "acodec": "mp4a.40.2",
                    "abr": 129.0,
                    "url": "https://rr1.googlevideo.com/videoplayback?c=VISIONOS&itag=140",
                    "http_headers": {
                        "User-Agent": "VisionUA/2.0",
                        "Referer": "https://www.youtube.com/",
                        "Origin": "https://www.youtube.com"
                    }
                },
                {
                    "format_id": "251",
                    "ext": "webm",
                    "protocol": "https",
                    "vcodec": "none",
                    "acodec": "opus",
                    "abr": 144.0,
                    "url": "https://rr1.googlevideo.com/videoplayback?c=ANDROID_VR&itag=251",
                    "cookies": "VISITOR_INFO1_LIVE=abc123; YSC=xyz"
                }
            ]
        });

        let cands = extract_candidates_from_json(&sample, true, "yt-dlp(test)");
        assert_eq!(cands.len(), 4);
        assert_eq!(cands[0].source, "yt-dlp(test)#251");
        assert!(!cands[0].is_hls);
        assert_eq!(cands[0].user_agent.as_deref(), Some("RootUA/1.0"));
        assert!(cands[0]
            .headers
            .iter()
            .any(|(k, v)| k == "Cookie" && v.contains("VISITOR_INFO1_LIVE=abc123")));

        assert_eq!(cands[1].source, "yt-dlp(test)#140");
        assert_eq!(cands[1].user_agent.as_deref(), Some("VisionUA/2.0"));
        assert_eq!(
            cands[1].referrer.as_deref(),
            Some("https://www.youtube.com/")
        );
        assert!(cands[1]
            .headers
            .iter()
            .any(|(k, v)| k == "Origin" && v == "https://www.youtube.com"));

        assert_eq!(cands[2].source, "yt-dlp(test)#234");
        assert!(cands[2].is_hls);
        assert_eq!(cands[3].source, "yt-dlp(test)#18");
    }

    #[test]
    fn picks_hls_audio_playlist_and_segment() {
        let master = r#"#EXTM3U
#EXT-X-MEDIA:URI="https://manifest.googlevideo.com/audio_low.m3u8",TYPE=AUDIO,GROUP-ID="233"
#EXT-X-MEDIA:URI="https://manifest.googlevideo.com/audio_high.m3u8",TYPE=AUDIO,GROUP-ID="234"
#EXT-X-STREAM-INF:BANDWIDTH=300000
https://manifest.googlevideo.com/video_360.m3u8
"#;
        assert_eq!(
            pick_hls_audio_playlist_url(master).as_deref(),
            Some("https://manifest.googlevideo.com/audio_high.m3u8")
        );

        let sub = "#EXTM3U\n#EXTINF:5.0,\nhttps://rr1.googlevideo.com/seg0.ts\n";
        assert_eq!(
            first_hls_segment_url(sub).as_deref(),
            Some("https://rr1.googlevideo.com/seg0.ts")
        );
    }

    #[test]
    fn extracts_innertube_direct_and_hls_candidates() {
        let payload = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 140,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 130000,
                        "url": "https://rr1.googlevideo.com/videoplayback?c=VISIONOS&itag=140"
                    },
                    {
                        "itag": 251,
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 145000,
                        "url": "https://rr1.googlevideo.com/videoplayback?c=VISIONOS&itag=251"
                    },
                    {
                        "itag": 137,
                        "mimeType": "video/mp4; codecs=\"avc1\"",
                        "bitrate": 2000000,
                        "url": "https://rr1.googlevideo.com/videoplayback?c=VISIONOS&itag=137"
                    }
                ],
                "hlsManifestUrl": "https://manifest.googlevideo.com/api/manifest/hls_variant/master.m3u8"
            }
        });

        let cands = extract_innertube_player_candidates(&payload, "TestUA", "innertube(VISIONOS)");
        assert_eq!(cands.len(), 3);
        assert!(cands[0].url.contains("itag=251"));
        assert!(!cands[0].is_hls);
        assert!(cands[1].url.contains("itag=140"));
        assert!(cands[2].is_hls);
    }
}
