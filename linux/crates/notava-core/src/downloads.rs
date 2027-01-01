use crate::models::Song;
use crate::stream::ytdlp::ResolvedStream;
use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "track".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn infer_extension(url: &str, content_type: Option<&str>) -> &'static str {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("webm") || lower.contains("opus") {
            return "webm";
        }
        if lower.contains("mp4") || lower.contains("m4a") || lower.contains("aac") {
            return "m4a";
        }
        if lower.contains("mpeg") || lower.contains("mp3") {
            return "mp3";
        }
        if lower.contains("ogg") {
            return "ogg";
        }
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains("mime=audio/mp4") || lower.contains(".m4a") {
        "m4a"
    } else {
        "webm"
    }
}

/// Downloads a resolved non-HLS stream into `music_dir` and returns `(file_path, size_bytes)`.
pub async fn download_stream_to_dir(
    song: &Song,
    stream: &ResolvedStream,
    music_dir: &Path,
) -> Result<(PathBuf, u64)> {
    if stream.is_hls {
        return Err(anyhow!(
            "HLS-only stream cannot be directly saved offline without ffmpeg"
        ));
    }
    tokio::fs::create_dir_all(music_dir).await?;

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut req = client.get(&stream.url);
    if let Some(ua) = &stream.user_agent {
        req = req.header("User-Agent", ua);
    }
    if let Some(ref_url) = &stream.referrer {
        req = req.header("Referer", ref_url);
    }
    for (k, v) in &stream.headers {
        req = req.header(k.as_str(), v.as_str());
    }

    let mut resp = req.send().await.context("failed to start download")?;
    if !resp.status().is_success() {
        return Err(anyhow!("download failed with HTTP {}", resp.status()));
    }
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let ext = infer_extension(&stream.url, ct.as_deref());
    let fname = format!(
        "{} [{}].{ext}",
        sanitize_filename(&song.title),
        song.video_id
    );
    let target = music_dir.join(&fname);
    let partial = music_dir.join(format!("{fname}.part"));

    let mut file = tokio::fs::File::create(&partial).await?;
    let mut size: u64 = 0;
    while let Some(chunk) = resp.chunk().await? {
        file.write_all(&chunk).await?;
        size += chunk.len() as u64;
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&partial, &target).await?;
    Ok((target, size))
}
