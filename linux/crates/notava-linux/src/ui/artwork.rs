use crate::ui::mesh_gradient::MeshPalette;
use gtk4::gdk;
use gtk4::glib;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_CACHE_BYTES: u64 = 200 * 1024 * 1024; // 200 MiB cap

fn url_hash(url: &str) -> String {
    let mut h = Sha256::new();
    h.update(url.as_bytes());
    let digest = h.finalize();
    let mut out = String::with_capacity(24);
    for b in &digest[..12] {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Async artwork loader with atomic disk writes, 200MB cache pruning, local `file://` support,
/// main-thread `gdk::Texture` decoding, and `MeshPalette` extraction.
#[derive(Clone)]
pub struct ArtworkLoader {
    http: reqwest::Client,
    cache_dir: PathBuf,
    texture_cache: Arc<Mutex<HashMap<String, gdk::Texture>>>,
    palette_cache: Arc<Mutex<HashMap<String, MeshPalette>>>,
}

impl ArtworkLoader {
    pub fn new(cache_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&cache_dir);
        let dir_c = cache_dir.clone();
        std::thread::spawn(move || prune_cache_dir(&dir_c, MAX_CACHE_BYTES));
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .build()
            .expect("artwork HTTP client");
        Self {
            http,
            cache_dir,
            texture_cache: Arc::new(Mutex::new(HashMap::new())),
            palette_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn local_path_for(&self, url: &str) -> PathBuf {
        if let Some(p) = url.strip_prefix("file://") {
            return PathBuf::from(p);
        }
        self.cache_dir.join(format!("{}.img", url_hash(url)))
    }

    /// Reads bytes from `file://` or disk cache, or downloads atomically via `.tmp` + rename.
    pub async fn fetch_bytes_and_path(&self, url: &str) -> Option<(Vec<u8>, PathBuf)> {
        if let Some(local) = url.strip_prefix("file://") {
            let path = PathBuf::from(local);
            let bytes = tokio::fs::read(&path).await.ok()?;
            return (!bytes.is_empty()).then_some((bytes, path));
        }
        let path = self.local_path_for(url);
        if let Ok(bytes) = tokio::fs::read(&path).await {
            if !bytes.is_empty() {
                return Some((bytes, path));
            }
        }
        let resp = self.http.get(url).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = resp.bytes().await.ok()?.to_vec();
        if bytes.is_empty() {
            return None;
        }
        let tmp = path.with_extension("img.tmp");
        if tokio::fs::write(&tmp, &bytes).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
        Some((bytes, path))
    }

    pub fn cached_texture(&self, url: &str) -> Option<gdk::Texture> {
        self.texture_cache.lock().ok()?.get(url).cloned()
    }

    pub fn cache_texture(&self, url: &str, tex: &gdk::Texture) {
        if let Ok(mut guard) = self.texture_cache.lock() {
            if guard.len() > 240 {
                guard.clear();
            }
            guard.insert(url.to_string(), tex.clone());
        }
    }

    pub fn cached_palette(&self, url: &str) -> Option<MeshPalette> {
        self.palette_cache.lock().ok()?.get(url).copied()
    }

    pub fn cache_palette(&self, url: &str, palette: MeshPalette) {
        if let Ok(mut guard) = self.palette_cache.lock() {
            if guard.len() > 120 {
                guard.clear();
            }
            guard.insert(url.to_string(), palette);
        }
    }

    /// Safely fetches raw bytes on the Tokio runtime; caller decodes `gdk::Texture` on the GTK main thread.
    pub async fn fetch_bytes_with_palette(&self, url: &str) -> Option<(Vec<u8>, MeshPalette)> {
        let (bytes, _) = self.fetch_bytes_and_path(url).await?;
        let palette = if let Some(p) = self.cached_palette(url) {
            p
        } else {
            let bytes_c = bytes.clone();
            let p = tokio::task::spawn_blocking(move || MeshPalette::from_image_bytes(&bytes_c))
                .await
                .unwrap_or_default();
            self.cache_palette(url, p);
            p
        };
        Some((bytes, palette))
    }
}

/// Decodes raw image bytes into a `gdk::Texture` strictly on the GTK main thread.
pub fn decode_texture_main_thread(bytes: Vec<u8>) -> Option<gdk::Texture> {
    let gbytes = glib::Bytes::from_owned(bytes);
    gdk::Texture::from_bytes(&gbytes).ok()
}

fn prune_cache_dir(dir: &std::path::Path, max_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let len = meta.len();
                let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                total += len;
                files.push((path, len, modified));
            }
        }
    }
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, t)| *t);
    for (path, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}
