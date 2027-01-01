use gtk4::gdk;
use gtk4::glib;
use image::imageops::FilterType;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

/// Async thumbnail loader with on-disk caching (also supplies `file://` URLs to MPRIS2)
/// and blurred backdrop generation for the full-screen player overlay.
#[derive(Clone)]
pub struct ArtworkLoader {
    http: reqwest::Client,
    cache_dir: PathBuf,
    texture_cache: Arc<Mutex<HashMap<String, gdk::Texture>>>,
    blur_cache: Arc<Mutex<HashMap<String, gdk::Texture>>>,
}

impl ArtworkLoader {
    pub fn new(cache_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&cache_dir);
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .build()
            .expect("artwork HTTP client");
        Self {
            http,
            cache_dir,
            texture_cache: Arc::new(Mutex::new(HashMap::new())),
            blur_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn local_path_for(&self, url: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.img", url_hash(url)))
    }

    /// Downloads (if uncached) and returns the disk path so MPRIS2 can emit `file://`.
    pub async fn fetch_bytes_and_path(&self, url: &str) -> Option<(Vec<u8>, PathBuf)> {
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
        let _ = tokio::fs::write(&path, &bytes).await;
        Some((bytes, path))
    }

    pub async fn load_texture(&self, url: &str) -> Option<gdk::Texture> {
        if let Ok(guard) = self.texture_cache.lock() {
            if let Some(tex) = guard.get(url) {
                return Some(tex.clone());
            }
        }
        let (bytes, _) = self.fetch_bytes_and_path(url).await?;
        let gbytes = glib::Bytes::from_owned(bytes);
        let texture = gdk::Texture::from_bytes(&gbytes).ok()?;
        if let Ok(mut guard) = self.texture_cache.lock() {
            if guard.len() > 240 {
                guard.clear();
            }
            guard.insert(url.to_string(), texture.clone());
        }
        Some(texture)
    }

    /// Generates a fast, rich Gaussian-blurred backdrop texture off the main thread.
    pub async fn load_blurred_backdrop(&self, url: &str) -> Option<gdk::Texture> {
        if let Ok(guard) = self.blur_cache.lock() {
            if let Some(tex) = guard.get(url) {
                return Some(tex.clone());
            }
        }
        let (bytes, _) = self.fetch_bytes_and_path(url).await?;
        let png_bytes = tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
            let img = image::load_from_memory(&bytes).ok()?;
            let small = img.resize_to_fill(160, 160, FilterType::Triangle);
            let blurred = small.blur(18.0);
            let mut cursor = std::io::Cursor::new(Vec::new());
            blurred
                .write_to(&mut cursor, image::ImageFormat::Png)
                .ok()?;
            Some(cursor.into_inner())
        })
        .await
        .ok()??;

        let gbytes = glib::Bytes::from_owned(png_bytes);
        let texture = gdk::Texture::from_bytes(&gbytes).ok()?;
        if let Ok(mut guard) = self.blur_cache.lock() {
            if guard.len() > 24 {
                guard.clear();
            }
            guard.insert(url.to_string(), texture.clone());
        }
        Some(texture)
    }
}
