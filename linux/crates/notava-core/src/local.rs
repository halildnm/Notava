use crate::models::Song;
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const SUPPORTED_EXTS: &[&str] = &["mp3", "flac", "opus", "ogg", "wav", "m4a", "aac", "webm"];

pub fn is_supported_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn stable_local_id(path: &Path) -> String {
    let mut h = Sha256::new();
    h.update(path.to_string_lossy().as_bytes());
    let digest = h.finalize();
    let hex = hex::encode(digest);
    format!("local:{}", &hex[..16])
}

fn format_mm_ss(secs: u64) -> String {
    let m = secs / 60;
    let s = secs % 60;
    format!("{m}:{s:02}")
}

/// Reads tags & embedded cover art from a single local audio file.
pub fn read_local_song(path: &Path, art_cache_dir: &Path) -> Song {
    let id = stable_local_id(path);
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Track")
        .to_string();

    let mut title = fallback_title;
    let mut artist = String::from("Local Artist");
    let mut album_name = None;
    let mut duration_secs = None;
    let mut thumbnail_url = None;

    if let Ok(tagged) = lofty::probe::Probe::open(path)
        .map(|p| p.options(ParseOptions::new().implicit_conversions(true)))
        .and_then(|p| p.read())
    {
        let dur = tagged.properties().duration().as_secs();
        if dur > 0 {
            duration_secs = Some(dur);
        }
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(t) = tag.title().filter(|s| !s.trim().is_empty()) {
                title = t.trim().to_string();
            }
            if let Some(a) = tag.artist().filter(|s| !s.trim().is_empty()) {
                artist = a.trim().to_string();
            }
            if let Some(al) = tag.album().filter(|s| !s.trim().is_empty()) {
                album_name = Some(al.trim().to_string());
            }
            if let Some(pic) = tag.pictures().first() {
                let hash = id.strip_prefix("local:").unwrap_or("art");
                let ext = if matches!(pic.mime_type(), Some(lofty::picture::MimeType::Png)) {
                    "png"
                } else {
                    "jpg"
                };
                let target = art_cache_dir.join(format!("local_{hash}.{ext}"));
                if !target.is_file() {
                    let _ = std::fs::create_dir_all(art_cache_dir);
                    let tmp = art_cache_dir.join(format!("local_{hash}.{ext}.tmp"));
                    if std::fs::write(&tmp, pic.data()).is_ok() {
                        let _ = std::fs::rename(&tmp, &target);
                    }
                }
                if target.is_file() {
                    thumbnail_url = Some(format!("file://{}", target.display()));
                }
            }
        }
    }

    Song {
        video_id: id,
        title,
        artist,
        artist_id: None,
        album_id: None,
        album_name,
        thumbnail_url,
        duration_text: duration_secs.map(format_mm_ss),
        duration_secs,
        is_explicit: false,
        is_video: false,
        local_path: Some(path.to_path_buf()),
    }
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with('.') {
                    continue;
                }
            }
            collect_files_recursive(&path, out, depth + 1);
        } else if path.is_file() && is_supported_audio_file(&path) {
            out.push(path);
        }
    }
}

/// Scans the given folders recursively for local audio files and returns `(Song, mtime)` pairs.
pub fn scan_music_folders(folders: &[PathBuf], art_cache_dir: &Path) -> Vec<(Song, i64)> {
    let mut files = Vec::new();
    for folder in folders {
        if folder.is_dir() {
            collect_files_recursive(folder, &mut files, 0);
        }
    }
    files.sort();
    files.dedup();
    files
        .into_iter()
        .map(|path| {
            let mtime = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let song = read_local_song(&path, art_cache_dir);
            (song, mtime)
        })
        .collect()
}
