use regex::Regex;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Parses a `Cookie` HTTP header into `(name, value)` pairs.
pub fn parse_cookie_map(cookie_header: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in cookie_header.split(';') {
        if let Some((k, v)) = pair.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key.to_string(), val.to_string());
            }
        }
    }
    map
}

/// Computes YouTube Music's `SAPISIDHASH` authorization header value.
///
/// Key precedence matches Android Notava (`Innertube.kt`):
/// `SAPISID` > `__Secure-3PAPISID` > `__Secure-1PAPISID`.
pub fn compute_sapisidhash(cookie: &str, origin: &str, timestamp_secs: u64) -> Option<String> {
    let map = parse_cookie_map(cookie);
    let sapisid = ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"]
        .into_iter()
        .find_map(|k| map.get(k))?;

    let mut hasher = Sha1::new();
    hasher.update(format!("{timestamp_secs} {sapisid} {origin}").as_bytes());
    let digest = hasher.finalize();
    let hex = to_lower_hex(&digest);
    Some(format!("SAPISIDHASH {timestamp_secs}_{hex}"))
}

fn to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Normalizes YouTube's `DATASYNC_ID` (matches `DataSyncId.kt`).
pub fn normalize_data_sync_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((prefix, suffix)) = trimmed.split_once("||") {
        let s = suffix.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
        let p = prefix.trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Extracts anonymous `visitorData` token from `https://www.youtube.com/sw.js_data`.
pub fn parse_visitor_data_from_sw_js(body: &str) -> Option<String> {
    static VISITOR_RE: OnceLock<Regex> = OnceLock::new();
    let re = VISITOR_RE.get_or_init(|| Regex::new(r"Cg[A-Za-z0-9_%-]{40,}").expect("valid regex"));
    let stripped = body
        .split_once('\n')
        .map(|(_, rest)| rest)
        .unwrap_or_else(|| body.get(5..).unwrap_or(body));
    re.find(stripped).map(|m| m.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sapisidhash_matches_known_sha1_vector_and_priority() {
        let cookie = "__Secure-1PAPISID=fallback1; __Secure-3PAPISID=fallback3; SAPISID=primary";
        let got = compute_sapisidhash(cookie, "https://music.youtube.com", 1_700_000_000).unwrap();
        let mut h = Sha1::new();
        h.update(b"1700000000 primary https://music.youtube.com");
        let expected = format!("SAPISIDHASH 1700000000_{}", to_lower_hex(&h.finalize()));
        assert_eq!(got, expected);

        let fallback = compute_sapisidhash(
            "__Secure-1PAPISID=one; __Secure-3PAPISID=three",
            "https://music.youtube.com",
            1_700_000_000,
        )
        .unwrap();
        let mut h3 = Sha1::new();
        h3.update(b"1700000000 three https://music.youtube.com");
        assert_eq!(
            fallback,
            format!("SAPISIDHASH 1700000000_{}", to_lower_hex(&h3.finalize()))
        );
    }

    #[test]
    fn normalizes_datasync_id() {
        assert_eq!(normalize_data_sync_id("abc||def"), Some("def".to_string()));
        assert_eq!(normalize_data_sync_id("abc||  "), Some("abc".to_string()));
        assert_eq!(normalize_data_sync_id("single"), Some("single".to_string()));
        assert_eq!(normalize_data_sync_id("   "), None);
    }

    #[test]
    fn extracts_visitor_data_from_sw_js() {
        let token = "Cg1234567890abcdefghijklmnopqrstuvwxyzABCDEF12345";
        let body = format!(")]}}'\n[[\"a\",\"{token}\"]]");
        assert_eq!(parse_visitor_data_from_sw_js(&body).as_deref(), Some(token));
    }
}
