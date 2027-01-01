use crate::models::LyricLine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeniusAnnotation {
    pub fragment: String,
    pub body: String,
    pub url: Option<String>,
    pub verified: bool,
    pub votes: i64,
}

fn normalize_text(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Searches Genius keyless public endpoints for community annotations on a track.
pub async fn fetch_genius_annotations(title: &str, artist: &str) -> Vec<GeniusAnnotation> {
    let query = format!(
        "{} {}",
        crate::parser::clean_artist_for_search(artist),
        crate::parser::clean_title_for_search(title)
    );
    if query.trim().is_empty() {
        return Vec::new();
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) Notava/1.0")
        .build()
    {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let mut search_url = match url::Url::parse("https://genius.com/api/search/multi") {
        Ok(u) => u,
        Err(_) => return Vec::new(),
    };
    search_url.query_pairs_mut().append_pair("q", query.trim());

    let Ok(resp) = client.get(search_url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };

    let target_title = normalize_text(&crate::parser::clean_title_for_search(title));
    let Some(song_id) = pick_best_song_id(&json, &target_title) else {
        return Vec::new();
    };

    let ref_url = format!(
        "https://genius.com/api/referents?song_id={song_id}&text_format=plain&per_page=50&page=1"
    );
    let Ok(ref_resp) = client.get(&ref_url).send().await else {
        return Vec::new();
    };
    if !ref_resp.status().is_success() {
        return Vec::new();
    }
    let Ok(ref_json) = ref_resp.json::<Value>().await else {
        return Vec::new();
    };

    parse_referents(&ref_json)
}

fn pick_best_song_id(root: &Value, target_title_norm: &str) -> Option<u64> {
    let sections = root.get("response")?.get("sections")?.as_array()?;
    let mut fallback = None;
    for sec in sections {
        if sec.get("type").and_then(Value::as_str) != Some("song") {
            continue;
        }
        let Some(hits) = sec.get("hits").and_then(Value::as_array) else {
            continue;
        };
        for hit in hits {
            let Some(res) = hit.get("result") else {
                continue;
            };
            let Some(id) = res.get("id").and_then(Value::as_u64) else {
                continue;
            };
            if fallback.is_none() {
                fallback = Some(id);
            }
            let cand = normalize_text(res.get("title").and_then(Value::as_str).unwrap_or(""));
            if !target_title_norm.is_empty()
                && (cand.contains(target_title_norm) || target_title_norm.contains(&cand))
            {
                return Some(id);
            }
        }
    }
    fallback
}

pub fn parse_referents(root: &Value) -> Vec<GeniusAnnotation> {
    let mut out = Vec::new();
    let Some(arr) = root
        .get("response")
        .and_then(|r| r.get("referents"))
        .and_then(Value::as_array)
    else {
        return out;
    };
    for r in arr {
        let fragment = r
            .get("fragment")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if fragment.is_empty() {
            continue;
        }
        let Some(ann) = r
            .get("annotations")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        else {
            continue;
        };
        let body = ann
            .get("body")
            .and_then(|b| b.get("plain"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if body.is_empty() {
            continue;
        }
        out.push(GeniusAnnotation {
            fragment,
            body,
            url: r.get("url").and_then(Value::as_str).map(str::to_string),
            verified: ann
                .get("verified")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            votes: ann.get("votes_total").and_then(Value::as_i64).unwrap_or(0),
        });
    }
    out
}

/// Aligns Genius annotations to line indices in `lines`.
pub fn align_annotations_to_lines(
    annotations: &[GeniusAnnotation],
    lines: &[LyricLine],
) -> HashMap<usize, GeniusAnnotation> {
    let mut map = HashMap::new();
    if annotations.is_empty() || lines.is_empty() {
        return map;
    }
    let norm_lines: Vec<String> = lines.iter().map(|l| normalize_text(&l.text)).collect();
    for ann in annotations {
        let frag_norm = normalize_text(&ann.fragment);
        if frag_norm.len() < 4 {
            continue;
        }
        for (idx, line_norm) in norm_lines.iter().enumerate() {
            if line_norm.len() < 4 || map.contains_key(&idx) {
                continue;
            }
            if frag_norm.contains(line_norm) || line_norm.contains(&frag_norm) {
                map.insert(idx, ann.clone());
                break;
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_aligns_genius_referents() {
        let payload = json!({
            "response": {
                "referents": [{
                    "fragment": "And in the naked light I saw",
                    "url": "https://genius.com/123",
                    "annotations": [{
                        "body": { "plain": "Opening line evoking sudden clarity." },
                        "verified": true,
                        "votes_total": 42
                    }]
                }]
            }
        });
        let anns = parse_referents(&payload);
        assert_eq!(anns.len(), 1);
        let lines = vec![LyricLine {
            time_ms: 0,
            end_ms: None,
            text: "And in the naked light I saw".into(),
            words: vec![],
        }];
        let aligned = align_annotations_to_lines(&anns, &lines);
        assert!(aligned.contains_key(&0));
        assert!(aligned[&0].verified);
    }
}
