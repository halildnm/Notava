use crate::models::Song;
use md5::{Digest, Md5};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LISTENBRAINZ_URL: &str = "https://api.listenbrainz.org/1/submit-listens";
const LASTFM_URL: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Debug, Clone, Default)]
pub struct ScrobbleConfig {
    pub listenbrainz_enabled: bool,
    pub listenbrainz_token: String,
    pub lastfm_enabled: bool,
    pub lastfm_api_key: String,
    pub lastfm_secret: String,
    pub lastfm_session_key: String,
    pub discord_rpc_enabled: bool,
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Submits `playing_now` or a completed `single` listen to ListenBrainz.
pub async fn listenbrainz_submit(
    token: &str,
    song: &Song,
    playing_now: bool,
) -> anyhow::Result<()> {
    if token.trim().is_empty() {
        return Ok(());
    }
    let listen_type = if playing_now { "playing_now" } else { "single" };
    let mut meta = serde_json::Map::new();
    meta.insert("artist_name".into(), json!(song.artist));
    meta.insert("track_name".into(), json!(song.title));
    if let Some(ref album) = song.album_name {
        meta.insert("release_name".into(), json!(album));
    }
    let mut item = serde_json::Map::new();
    item.insert("track_metadata".into(), serde_json::Value::Object(meta));
    if !playing_now {
        item.insert("listened_at".into(), json!(unix_secs()));
    }
    let body = json!({
        "listen_type": listen_type,
        "payload": [serde_json::Value::Object(item)],
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()?;
    let resp = client
        .post(LISTENBRAINZ_URL)
        .header("Authorization", format!("Token {}", token.trim()))
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("ListenBrainz HTTP {}", resp.status());
    }
    Ok(())
}

/// Computes Last.fm `api_sig` (MD5 over sorted key/value pairs + secret).
pub fn lastfm_sign(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut buf = String::new();
    for (k, v) in params {
        if k == "format" {
            continue;
        }
        buf.push_str(k);
        buf.push_str(v);
    }
    buf.push_str(secret);
    let mut h = Md5::new();
    h.update(buf.as_bytes());
    hex::encode(h.finalize())
}

/// Submits `track.updateNowPlaying` or `track.scrobble` to Last.fm.
pub async fn lastfm_submit(
    api_key: &str,
    secret: &str,
    session_key: &str,
    song: &Song,
    playing_now: bool,
) -> anyhow::Result<()> {
    if api_key.trim().is_empty() || secret.trim().is_empty() || session_key.trim().is_empty() {
        return Ok(());
    }
    let mut params = BTreeMap::new();
    params.insert("api_key".into(), api_key.trim().to_string());
    params.insert("sk".into(), session_key.trim().to_string());
    params.insert("artist".into(), song.artist.clone());
    params.insert("track".into(), song.title.clone());
    if let Some(ref album) = song.album_name {
        params.insert("album".into(), album.clone());
    }
    if playing_now {
        params.insert("method".into(), "track.updateNowPlaying".into());
    } else {
        params.insert("method".into(), "track.scrobble".into());
        params.insert("timestamp".into(), unix_secs().to_string());
    }
    let sig = lastfm_sign(&params, secret.trim());
    params.insert("api_sig".into(), sig);
    params.insert("format".into(), "json".into());

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()?;
    let resp = client.post(LASTFM_URL).form(&params).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("Last.fm HTTP {}", resp.status());
    }
    Ok(())
}

/// Updates Discord Rich Presence over the local Linux Unix IPC socket (zero extra crates).
pub fn update_discord_presence(song: Option<&Song>, playing: bool) {
    let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    let base = std::path::PathBuf::from(runtime_dir);
    let mut stream_opt = None;
    for i in 0..10 {
        let sock = base.join(format!("discord-ipc-{i}"));
        if sock.exists() {
            if let Ok(s) = UnixStream::connect(&sock) {
                stream_opt = Some(s);
                break;
            }
        }
    }
    let Some(mut stream) = stream_opt else {
        return;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let handshake = json!({ "v": 1, "client_id": "1349012345678901234" }).to_string();
    if write_ipc_frame(&mut stream, 0, &handshake).is_err() {
        return;
    }

    let activity = song.map(|s| {
        let state_label = if playing {
            format!("by {}", s.artist)
        } else {
            format!("Paused · {}", s.artist)
        };
        json!({
            "type": 2,
            "details": s.title,
            "state": state_label,
            "assets": {
                "large_text": "Notava for Linux"
            }
        })
    });

    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": activity,
        },
        "nonce": unix_secs().to_string(),
    })
    .to_string();
    let _ = write_ipc_frame(&mut stream, 1, &payload);
}

fn write_ipc_frame(stream: &mut UnixStream, opcode: u32, payload: &str) -> std::io::Result<()> {
    let bytes = payload.as_bytes();
    stream.write_all(&opcode.to_le_bytes())?;
    stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lastfm_signature_is_deterministic_md5() {
        let mut params = BTreeMap::new();
        params.insert("api_key".into(), "k".into());
        params.insert("artist".into(), "a".into());
        params.insert("track".into(), "t".into());
        let sig = lastfm_sign(&params, "sec");
        assert_eq!(sig.len(), 32);
        assert_eq!(sig, lastfm_sign(&params, "sec"));
    }
}
