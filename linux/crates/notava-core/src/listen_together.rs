use anyhow::{anyhow, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

pub const DEFAULT_JAM_SERVER: &str = "https://bitchord-67v8.onrender.com";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyMember {
    pub user_id: String,
    pub display_name: String,
    pub is_host: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JamEvent {
    Connected {
        code: String,
        server: String,
        is_host: bool,
    },
    Members(Vec<PartyMember>),
    RemoteControl {
        action: String,
        video_id: Option<String>,
        title: Option<String>,
        artist: Option<String>,
        position_secs: Option<f64>,
        playing: Option<bool>,
    },
    Disconnected(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub enum JamCommand {
    SendControl { action: String, payload: Value },
    Leave,
}

/// Parses a room code or invite URL (`https://bitchord.kushagrasingh.in/invite/<CODE>?server=<URL>`
/// or `notava://jam/<CODE>`) into `(code, optional_server)`.
pub fn parse_invite_input(raw: &str) -> Option<(String, Option<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        let parsed = url::Url::parse(trimmed).ok()?;
        let segs: Vec<&str> = parsed
            .path_segments()
            .map(|s| s.filter(|p| !p.is_empty()).collect())
            .unwrap_or_default();
        let code = segs.last()?.to_ascii_uppercase();
        if code.len() < 4 || code.len() > 16 {
            return None;
        }
        let server = parsed
            .query_pairs()
            .find(|(k, _)| k == "server")
            .map(|(_, v)| v.to_string());
        return Some((code, server));
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.len() >= 4 && upper.len() <= 16 && upper.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Some((upper, None))
    } else {
        None
    }
}

pub fn format_invite_link(code: &str, server: &str) -> String {
    let s = server.trim_end_matches('/');
    if s == DEFAULT_JAM_SERVER {
        format!("https://bitchord.kushagrasingh.in/invite/{code}")
    } else {
        format!(
            "https://bitchord.kushagrasingh.in/invite/{code}?server={}",
            url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>()
        )
    }
}

#[derive(Clone)]
pub struct JamHandle {
    cmd_tx: mpsc::Sender<JamCommand>,
    pub code: String,
    pub server: String,
    pub is_host: bool,
}

impl JamHandle {
    pub fn send_control(&self, action: &str, payload: Value) {
        let _ = self.cmd_tx.try_send(JamCommand::SendControl {
            action: action.to_string(),
            payload,
        });
    }

    pub fn leave(&self) {
        let _ = self.cmd_tx.try_send(JamCommand::Leave);
    }
}

fn device_id() -> String {
    format!("linux-{}", std::process::id())
}

fn normalize_server(server: &str) -> String {
    let s = server.trim().trim_end_matches('/');
    if s.is_empty() {
        DEFAULT_JAM_SERVER.to_string()
    } else if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://{s}")
    }
}

fn ws_url(base_http: &str, code: &str, user_id: &str) -> String {
    let ws_base = base_http
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    format!(
        "{ws_base}/ws/parties/{code}?userId={}",
        url::form_urlencoded::byte_serialize(user_id.as_bytes()).collect::<String>()
    )
}

/// Creates a new Listen Together party on the shared Go backend and opens the WebSocket.
pub async fn create_party(
    server: &str,
    display_name: &str,
    event_tx: mpsc::Sender<JamEvent>,
) -> Result<JamHandle> {
    let base = normalize_server(server);
    let user_id = format!("notava-linux-{}", chrono_like_nonce());
    let body = json!({
        "userId": user_id,
        "deviceId": device_id(),
        "displayName": display_name.trim().chars().take(60).collect::<String>(),
        "autoplayEnabled": true,
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let resp = client
        .post(format!("{base}/api/parties"))
        .json(&body)
        .send()
        .await
        .context("failed to reach Listen Together server")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("create party HTTP {status}: {text}"));
    }
    let val: Value = resp.json().await?;
    let code = val
        .get("code")
        .or_else(|| val.get("party").and_then(|p| p.get("code")))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("missing room code in server response"))?
        .to_string();
    spawn_ws_loop(base, code, user_id, true, event_tx).await
}

/// Joins an existing Listen Together party by code and opens the WebSocket.
pub async fn join_party(
    server: &str,
    code: &str,
    display_name: &str,
    event_tx: mpsc::Sender<JamEvent>,
) -> Result<JamHandle> {
    let base = normalize_server(server);
    let clean_code = code.trim().to_ascii_uppercase();
    let user_id = format!("notava-linux-{}", chrono_like_nonce());
    let body = json!({
        "userId": user_id,
        "deviceId": device_id(),
        "displayName": display_name.trim().chars().take(60).collect::<String>(),
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let resp = client
        .post(format!("{base}/api/parties/{clean_code}/join"))
        .json(&body)
        .send()
        .await
        .context("failed to reach Listen Together server")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("join party HTTP {status}: {text}"));
    }
    spawn_ws_loop(base, clean_code, user_id, false, event_tx).await
}

fn chrono_like_nonce() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
}

async fn spawn_ws_loop(
    server: String,
    code: String,
    user_id: String,
    is_host: bool,
    event_tx: mpsc::Sender<JamEvent>,
) -> Result<JamHandle> {
    let url = ws_url(&server, &code, &user_id);
    let (ws_stream, _) = tokio_tungstenite::connect_async(&url)
        .await
        .context("failed to connect Listen Together WebSocket")?;
    let (mut sink, mut stream) = ws_stream.split();
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<JamCommand>(32);

    let _ = event_tx
        .send(JamEvent::Connected {
            code: code.clone(),
            server: server.clone(),
            is_host,
        })
        .await;

    let server_c = server.clone();
    let code_c = code.clone();
    tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(20));
        loop {
            tokio::select! {
                _ = ping.tick() => {
                    let frame = json!({ "type": "ping" }).to_string();
                    if sink.send(Message::Text(frame)).await.is_err() {
                        break;
                    }
                }
                cmd = cmd_rx.recv() => {
                    match cmd {
                        Some(JamCommand::SendControl { action, payload }) => {
                            let mut obj = serde_json::Map::new();
                            obj.insert("type".into(), json!("control"));
                            obj.insert("action".into(), json!(action));
                            if let Value::Object(extra) = payload {
                                for (k, v) in extra {
                                    obj.insert(k, v);
                                }
                            }
                            if sink.send(Message::Text(Value::Object(obj).to_string())).await.is_err() {
                                break;
                            }
                        }
                        Some(JamCommand::Leave) | None => {
                            let _ = sink.send(Message::Close(None)).await;
                            let client = reqwest::Client::new();
                            let _ = client
                                .post(format!("{server_c}/api/parties/{code_c}/leave"))
                                .json(&json!({ "userId": user_id, "deviceId": device_id() }))
                                .send()
                                .await;
                            break;
                        }
                    }
                }
                msg = stream.next() => {
                    match msg {
                        Some(Ok(Message::Text(txt))) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                                handle_server_frame(val, &event_tx).await;
                            }
                        }
                        Some(Ok(Message::Close(_))) | None => break,
                        Some(Err(e)) => {
                            let _ = event_tx.send(JamEvent::Error(e.to_string())).await;
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
        let _ = event_tx
            .send(JamEvent::Disconnected("closed".to_string()))
            .await;
    });

    Ok(JamHandle {
        cmd_tx,
        code,
        server,
        is_host,
    })
}

async fn handle_server_frame(val: Value, event_tx: &mpsc::Sender<JamEvent>) {
    let ftype = val.get("type").and_then(Value::as_str).unwrap_or("");
    match ftype {
        "members" => {
            let mut members = Vec::new();
            if let Some(arr) = val.get("members").and_then(Value::as_array) {
                for m in arr {
                    let uid = m
                        .get("userId")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let name = m
                        .get("displayName")
                        .and_then(Value::as_str)
                        .unwrap_or("Listener")
                        .to_string();
                    let is_host = m.get("isHost").and_then(Value::as_bool).unwrap_or(false);
                    members.push(PartyMember {
                        user_id: uid,
                        display_name: name,
                        is_host,
                    });
                }
            }
            let _ = event_tx.send(JamEvent::Members(members)).await;
        }
        "state" => {
            let state = val.get("state").unwrap_or(&val);
            let playing = state.get("playing").and_then(Value::as_bool);
            let pos = state
                .get("positionMs")
                .and_then(Value::as_f64)
                .map(|ms| ms / 1000.0);
            let track = state.get("track").or_else(|| state.get("currentTrack"));
            let vid = track
                .and_then(|t| t.get("videoId"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let title = track
                .and_then(|t| t.get("title"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let artist = track
                .and_then(|t| t.get("artist"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let _ = event_tx
                .send(JamEvent::RemoteControl {
                    action: "state".to_string(),
                    video_id: vid,
                    title,
                    artist,
                    position_secs: pos,
                    playing,
                })
                .await;
        }
        "error" => {
            let msg = val
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("room error")
                .to_string();
            let _ = event_tx.send(JamEvent::Error(msg)).await;
        }
        "bye" => {
            let _ = event_tx
                .send(JamEvent::Disconnected("host ended party".to_string()))
                .await;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jam_codes_and_invite_links() {
        assert_eq!(
            parse_invite_input("abc123"),
            Some(("ABC123".to_string(), None))
        );
        assert_eq!(
            parse_invite_input(
                "https://bitchord.kushagrasingh.in/invite/room99?server=https://my.srv"
            ),
            Some(("ROOM99".to_string(), Some("https://my.srv".to_string())))
        );
        assert!(parse_invite_input("x").is_none());
    }
}
