use crate::models::{LyricLine, LyricWord};
use regex::Regex;
use std::sync::OnceLock;

/// Cleans YouTube video suffixes while preserving `(Remix)`, `(Live)`, `(Acoustic)`.
pub fn clean_title_for_search(title: &str) -> String {
    static NOISE_RE: OnceLock<Regex> = OnceLock::new();
    let re = NOISE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\s*[\(\[](official\s*(music\s*)?video|official\s*audio|lyric\s*video|lyrics|visualizer|hd|4k|mv|feat\.?[^\]\)]*|ft\.?[^\]\)]*)[\)\]]",
        )
        .expect("valid regex")
    });
    let cleaned = re.replace_all(title, "");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strips YouTube's `" - Topic"` channel suffix from artist names.
pub fn clean_artist_for_search(artist: &str) -> String {
    artist
        .trim()
        .strip_suffix(" - Topic")
        .unwrap_or(artist.trim())
        .trim()
        .to_string()
}

fn parse_timestamp_ms(ts: &str) -> Option<u64> {
    let ts = ts.trim();
    if let Some(secs_str) = ts.strip_suffix('s') {
        let secs: f64 = secs_str.trim().parse().ok()?;
        if secs < 0.0 {
            return None;
        }
        return Some((secs * 1000.0).round() as u64);
    }
    let parts: Vec<&str> = ts.split(':').collect();
    if parts.len() == 2 || parts.len() == 3 {
        let (hours, mins, sec_part) = if parts.len() == 3 {
            (
                parts[0].trim().parse::<u64>().ok()?,
                parts[1].trim().parse::<u64>().ok()?,
                parts[2].trim(),
            )
        } else {
            (0, parts[0].trim().parse::<u64>().ok()?, parts[1].trim())
        };
        let (sec_str, frac_str) = match sec_part
            .split_once('.')
            .or_else(|| sec_part.split_once(','))
        {
            Some((s, f)) => (s, Some(f)),
            None => (sec_part, None),
        };
        let secs: u64 = sec_str.trim().parse().ok()?;
        let millis = match frac_str {
            Some(f) if f.len() == 1 => f.parse::<u64>().ok()? * 100,
            Some(f) if f.len() == 2 => f.parse::<u64>().ok()? * 10,
            Some(f) if f.len() >= 3 => {
                let first3: String = f.chars().take(3).collect();
                first3.parse::<u64>().ok()?
            }
            _ => 0,
        };
        return Some(hours * 3_600_000 + mins * 60_000 + secs * 1_000 + millis);
    }
    None
}

/// Parses standard LRC, multi-timestamp LRC, and Enhanced LRC (`<mm:ss.xx>word`).
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    static WORD_RE: OnceLock<Regex> = OnceLock::new();
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"\[(\d{1,2}:\d{2}(?:[.,]\d{1,3})?)\]").unwrap());
    let word_re =
        WORD_RE.get_or_init(|| Regex::new(r"<(\d{1,2}:\d{2}(?:[.,]\d{1,3})?)>([^<]*)").unwrap());

    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut timestamps = Vec::new();
        let mut last_end = 0;
        for cap in tag_re.captures_iter(trimmed) {
            let m = cap.get(0).unwrap();
            if m.start() != last_end && !trimmed[last_end..m.start()].trim().is_empty() {
                break;
            }
            if let Some(ms) = parse_timestamp_ms(&cap[1]) {
                timestamps.push(ms);
            }
            last_end = m.end();
        }
        if timestamps.is_empty() {
            continue;
        }
        let content = trimmed[last_end..].trim();
        if content.is_empty() {
            continue;
        }

        let mut words = Vec::new();
        let mut plain_text = String::new();
        if word_re.is_match(content) {
            let caps: Vec<_> = word_re.captures_iter(content).collect();
            for (i, cap) in caps.iter().enumerate() {
                let Some(start_ms) = parse_timestamp_ms(&cap[1]) else {
                    continue;
                };
                let text = cap[2].to_string();
                let end_ms = caps
                    .get(i + 1)
                    .and_then(|next| parse_timestamp_ms(&next[1]))
                    .unwrap_or(start_ms + 400);
                plain_text.push_str(&text);
                words.push(LyricWord {
                    start_ms,
                    end_ms,
                    text,
                });
            }
        } else {
            plain_text = content.to_string();
        }

        let final_text = plain_text.trim().to_string();
        if final_text.is_empty() {
            continue;
        }
        for ts in timestamps {
            out.push(LyricLine {
                time_ms: ts,
                end_ms: None,
                text: final_text.clone(),
                words: words.clone(),
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

/// Parses TTML synced lyrics (`<p begin="..." end="...">` and optional `<span>` word timings).
pub fn parse_ttml(xml: &str) -> Vec<LyricLine> {
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for node in doc.descendants().filter(|n| n.has_tag_name("p")) {
        let Some(begin) = node.attribute("begin").and_then(parse_timestamp_ms) else {
            continue;
        };
        let end = node.attribute("end").and_then(parse_timestamp_ms);
        let mut words = Vec::new();
        let mut full = String::new();

        for child in node.children() {
            if child.has_tag_name("span") {
                let txt = child.text().unwrap_or("");
                if !txt.is_empty() {
                    if let Some(wb) = child.attribute("begin").and_then(parse_timestamp_ms) {
                        let we = child
                            .attribute("end")
                            .and_then(parse_timestamp_ms)
                            .unwrap_or(wb + 350);
                        words.push(LyricWord {
                            start_ms: wb,
                            end_ms: we,
                            text: txt.to_string(),
                        });
                    }
                    full.push_str(txt);
                }
            } else if let Some(txt) = child.text() {
                full.push_str(txt);
            }
        }
        let text = full.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            lines.push(LyricLine {
                time_ms: begin,
                end_ms: end,
                text,
                words,
            });
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

/// Wraps plain text lyrics into unsynced `LyricLine`s.
pub fn parse_plain(text: &str) -> Vec<LyricLine> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| LyricLine {
            time_ms: 0,
            end_ms: None,
            text: l.to_string(),
            words: Vec::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_video_noise_preserving_remix() {
        assert_eq!(
            clean_title_for_search("Deli Eylül (Official Video) [HD]"),
            "Deli Eylül"
        );
        assert_eq!(
            clean_title_for_search("Midnight City (Eric Prydz Remix) (Official Audio)"),
            "Midnight City (Eric Prydz Remix)"
        );
        assert_eq!(
            clean_artist_for_search("Hüsnü Arkan - Topic"),
            "Hüsnü Arkan"
        );
    }

    #[test]
    fn parses_standard_multi_and_enhanced_lrc() {
        let raw = "[ar:Artist]\n[00:10.50][00:40.00] Chorus line\n[00:15.00]<00:15.00>Hello <00:15.40>world\n";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, 10_500);
        assert_eq!(lines[0].text, "Chorus line");
        assert_eq!(lines[1].words.len(), 2);
        assert_eq!(lines[1].words[0].text, "Hello ");
        assert_eq!(lines[1].words[0].end_ms, 15_400);
        assert_eq!(lines[2].time_ms, 40_000);
    }

    #[test]
    fn parses_ttml_word_timings() {
        let xml = r#"<tt><body><div><p begin="00:01.000" end="00:04.000"><span begin="00:01.000" end="00:02.000">Deli </span><span begin="00:02.000" end="00:03.500">Eylül</span></p></div></body></tt>"#;
        let lines = parse_ttml(xml);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Deli Eylül");
        assert_eq!(lines[0].words.len(), 2);
        assert_eq!(lines[0].end_ms, Some(4_000));
    }

    #[test]
    fn parses_hhmmss_and_seconds_timestamps() {
        let xml = r#"<tt><body><div><p begin="01:02:03.456" end="01:02:07.000">Long set</p><p begin="12.5s" end="15.0s">Short</p></div></body></tt>"#;
        let lines = parse_ttml(xml);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 12_500);
        assert_eq!(lines[0].end_ms, Some(15_000));
        assert_eq!(lines[1].time_ms, 3_723_456);
        assert_eq!(lines[1].end_ms, Some(3_727_000));
    }
}
