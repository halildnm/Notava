use lru::LruCache;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::process::Command;

const URL_CACHE_MAX: usize = 128;
const URL_TTL: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Debug, Error)]
pub enum StreamResolveError {
    #[error("yt-dlp not found. Fedora: sudo dnf install yt-dlp | Arch: sudo pacman -S yt-dlp")]
    YtDlpMissing,
    #[error("yt-dlp failed: {0}")]
    ProcessFailed(String),
    #[error("yt-dlp returned no playable audio URL")]
    EmptyOutput,
}

#[derive(Clone)]
struct CachedUrl {
    url: String,
    expires_at: Instant,
}

/// Resolves YouTube Music audio stream URLs via the system `yt-dlp` binary,
/// cached in memory for 2 hours so replays and seeking stay instant.
#[derive(Clone)]
pub struct YtDlpResolver {
    cache: Arc<Mutex<LruCache<String, CachedUrl>>>,
}

impl Default for YtDlpResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl YtDlpResolver {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(Mutex::new(LruCache::new(
                NonZeroUsize::new(URL_CACHE_MAX).expect("non-zero"),
            ))),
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

    pub async fn resolve_audio_url(&self, video_id: &str) -> Result<String, StreamResolveError> {
        if let Ok(mut guard) = self.cache.lock() {
            if let Some(entry) = guard.get(video_id) {
                if Instant::now() < entry.expires_at {
                    return Ok(entry.url.clone());
                }
            }
        }

        let watch_url = format!("https://music.youtube.com/watch?v={video_id}");
        let output = Command::new("yt-dlp")
            .args([
                "-f",
                "bestaudio[ext=webm]/bestaudio[ext=m4a]/bestaudio",
                "-g",
                "--no-playlist",
                "--no-warnings",
                "--socket-timeout",
                "15",
                &watch_url,
            ])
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
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(StreamResolveError::ProcessFailed(stderr));
        }

        let url = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("http://") || l.starts_with("https://"))
            .map(str::to_string)
            .ok_or(StreamResolveError::EmptyOutput)?;

        if let Ok(mut guard) = self.cache.lock() {
            guard.put(
                video_id.to_string(),
                CachedUrl {
                    url: url.clone(),
                    expires_at: Instant::now() + URL_TTL,
                },
            );
        }
        Ok(url)
    }

    pub fn invalidate(&self, video_id: &str) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.pop(video_id);
        }
    }
}
