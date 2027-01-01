use crate::stream::ytdlp::ResolvedStream;
use anyhow::{Context, Result};
use lru::LruCache;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tracing::debug;

const MAX_TARGETS: usize = 64;
const MAX_HEADER_BYTES: usize = 16 * 1024;

#[derive(Clone)]
struct ProxyTarget {
    url: String,
    user_agent: Option<String>,
    referrer: Option<String>,
    headers: Vec<(String, String)>,
    force_ipv4: bool,
}

/// Localhost HTTP/1.1 loopback relay that streams non-HLS audio bytes to `libmpv`
/// with the exact `User-Agent`, `Referer`, custom headers, and IP family used during resolution.
#[derive(Clone)]
pub struct StreamProxy {
    port: u16,
    next_id: Arc<AtomicU64>,
    targets: Arc<Mutex<LruCache<String, ProxyTarget>>>,
}

impl StreamProxy {
    /// Binds `127.0.0.1:0` synchronously and spawns the accept loop on `rt`.
    pub fn start(rt: &tokio::runtime::Handle) -> Result<Self> {
        let std_listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .context("failed to bind local stream proxy")?;
        std_listener
            .set_nonblocking(true)
            .context("failed to set stream proxy non-blocking")?;
        let port = std_listener.local_addr()?.port();

        let _guard = rt.enter();
        let listener = TcpListener::from_std(std_listener)
            .context("failed to convert stream proxy listener to tokio")?;

        let http_default = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let http_ipv4 = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
            .build()
            .unwrap_or_else(|_| http_default.clone());

        let targets = Arc::new(Mutex::new(LruCache::new(
            NonZeroUsize::new(MAX_TARGETS).expect("non-zero"),
        )));

        let targets_loop = targets.clone();
        rt.spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((socket, _)) => {
                        let t = targets_loop.clone();
                        let cd = http_default.clone();
                        let c4 = http_ipv4.clone();
                        tokio::spawn(async move {
                            if let Err(e) = handle_connection(socket, t, cd, c4).await {
                                debug!("stream proxy connection ended: {e}");
                            }
                        });
                    }
                    Err(e) => {
                        debug!("stream proxy accept error: {e}");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        });

        Ok(Self {
            port,
            next_id: Arc::new(AtomicU64::new(1)),
            targets,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Registers `stream` and returns a local playback URL for `libmpv`.
    pub fn register(&self, stream: &ResolvedStream) -> String {
        let token = self.next_id.fetch_add(1, Ordering::Relaxed).to_string();
        let target = ProxyTarget {
            url: stream.url.clone(),
            user_agent: stream.user_agent.clone(),
            referrer: stream.referrer.clone(),
            headers: stream.headers.clone(),
            force_ipv4: stream.force_ipv4,
        };
        if let Ok(mut guard) = self.targets.lock() {
            guard.put(token.clone(), target);
        }
        format!("http://127.0.0.1:{}/s/{token}", self.port)
    }
}

async fn handle_connection(
    mut socket: TcpStream,
    targets: Arc<Mutex<LruCache<String, ProxyTarget>>>,
    http_default: reqwest::Client,
    http_ipv4: reqwest::Client,
) -> Result<()> {
    let raw_req = tokio::time::timeout(Duration::from_secs(10), read_http_headers(&mut socket))
        .await
        .map_err(|_| anyhow::anyhow!("stream proxy header read timed out"))??;
    if raw_req.is_empty() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&raw_req);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let is_head = match method {
        "GET" => false,
        "HEAD" => true,
        _ => {
            write_simple_error(&mut socket, 405, "Method Not Allowed").await;
            return Ok(());
        }
    };

    let Some(token) = path
        .strip_prefix("/s/")
        .map(|t| t.split('?').next().unwrap_or(t))
    else {
        write_simple_error(&mut socket, 404, "Not Found").await;
        return Ok(());
    };

    let target = {
        let Ok(mut guard) = targets.lock() else {
            write_simple_error(&mut socket, 500, "Internal Server Error").await;
            return Ok(());
        };
        guard.get(token).cloned()
    };

    let Some(target) = target else {
        write_simple_error(&mut socket, 404, "Not Found").await;
        return Ok(());
    };

    let mut range_header: Option<String> = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                let v = val.trim();
                if !v.is_empty() {
                    range_header = Some(v.to_string());
                }
            }
        }
    }

    let client = if target.force_ipv4 {
        &http_ipv4
    } else {
        &http_default
    };

    let mut req = if is_head {
        client.head(&target.url)
    } else {
        client.get(&target.url)
    };
    req = req.header("Accept-Encoding", "identity");
    if let Some(ref ua) = target.user_agent {
        req = req.header("User-Agent", ua);
    }
    if let Some(ref referer) = target.referrer {
        req = req.header("Referer", referer);
    }
    for (k, v) in &target.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if let Some(ref range) = range_header {
        req = req.header("Range", range.as_str());
    }

    let mut resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            debug!("upstream proxy request failed: {e}");
            write_simple_error(&mut socket, 502, "Bad Gateway").await;
            return Ok(());
        }
    };

    let status = resp.status();
    let reason = status.canonical_reason().unwrap_or("OK");
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", status.as_u16());
    for header_name in ["content-type", "content-length", "content-range"] {
        if let Some(val) = resp
            .headers()
            .get(header_name)
            .and_then(|v| v.to_str().ok())
        {
            let label = match header_name {
                "content-type" => "Content-Type",
                "content-length" => "Content-Length",
                "content-range" => "Content-Range",
                _ => header_name,
            };
            head.push_str(&format!("{label}: {val}\r\n"));
        }
    }
    head.push_str("Accept-Ranges: bytes\r\nConnection: close\r\n\r\n");

    if let Err(e) = socket.write_all(head.as_bytes()).await {
        if is_disconnect(&e) {
            return Ok(());
        }
        return Err(e.into());
    }

    if is_head {
        return Ok(());
    }

    while let Some(chunk) = resp.chunk().await? {
        if let Err(e) = socket.write_all(&chunk).await {
            if is_disconnect(&e) {
                return Ok(());
            }
            return Err(e.into());
        }
    }

    Ok(())
}

async fn read_http_headers(socket: &mut TcpStream) -> Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    loop {
        let n = socket.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= MAX_HEADER_BYTES {
            break;
        }
    }
    Ok(buf)
}

async fn write_simple_error(socket: &mut TcpStream, code: u16, reason: &str) {
    let msg = format!("HTTP/1.1 {code} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let _ = socket.write_all(msg.as_bytes()).await;
}

fn is_disconnect(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn spawn_mock_upstream() -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let payload = b"0123456789ABCDEF";
        let handle = tokio::spawn(async move {
            for _ in 0..4 {
                let Ok((mut s, _)) = listener.accept().await else {
                    break;
                };
                let raw = read_http_headers(&mut s).await.unwrap_or_default();
                let req = String::from_utf8_lossy(&raw).to_string();
                let lower = req.to_ascii_lowercase();
                assert!(lower.contains("user-agent: customplayer/9.0"));
                assert!(lower.contains("x-test-hdr: ok"));
                if req.starts_with("HEAD ") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: audio/webm\r\nContent-Length: {}\r\n\r\n",
                        payload.len()
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                } else if lower.contains("range: bytes=4-9") {
                    let slice = &payload[4..=9];
                    let resp = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/webm\r\nContent-Length: {}\r\nContent-Range: bytes 4-9/{}\r\n\r\n",
                        slice.len(),
                        payload.len()
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                    let _ = s.write_all(slice).await;
                } else {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: audio/webm\r\nContent-Length: {}\r\n\r\n",
                        payload.len()
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                    let _ = s.write_all(payload).await;
                }
            }
        });
        (port, handle)
    }

    #[tokio::test]
    async fn proxy_forwards_get_head_range_headers_and_404() {
        let (up_port, _up) = spawn_mock_upstream().await;
        let proxy = StreamProxy::start(&tokio::runtime::Handle::current()).unwrap();
        let stream = ResolvedStream {
            url: format!("http://127.0.0.1:{up_port}/audio.webm"),
            user_agent: Some("CustomPlayer/9.0".into()),
            referrer: Some("https://www.youtube.com/".into()),
            headers: vec![("X-Test-Hdr".into(), "ok".into())],
            is_hls: false,
            force_ipv4: true,
            source: "test".into(),
        };
        let local_url = proxy.register(&stream);
        let client = reqwest::Client::new();

        // Full GET
        let r_get = client.get(&local_url).send().await.unwrap();
        assert_eq!(r_get.status(), reqwest::StatusCode::OK);
        assert_eq!(r_get.bytes().await.unwrap().as_ref(), b"0123456789ABCDEF");

        // HEAD
        let r_head = client.head(&local_url).send().await.unwrap();
        assert_eq!(r_head.status(), reqwest::StatusCode::OK);
        assert_eq!(
            r_head
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok()),
            Some("16")
        );

        // Range 206
        let r_range = client
            .get(&local_url)
            .header("Range", "bytes=4-9")
            .send()
            .await
            .unwrap();
        assert_eq!(r_range.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            r_range
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok()),
            Some("bytes 4-9/16")
        );
        assert_eq!(r_range.bytes().await.unwrap().as_ref(), b"456789");

        // Unknown token -> 404
        let r_404 = client
            .get(format!("http://127.0.0.1:{}/s/nonexistent", proxy.port()))
            .send()
            .await
            .unwrap();
        assert_eq!(r_404.status(), reqwest::StatusCode::NOT_FOUND);
    }
}
