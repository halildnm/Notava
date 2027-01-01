use crate::models::{
    AlbumOrPlaylistPage, ArtistPage, BrowseKind, HomeChip, HomeFeed, HomeShelf, SearchHit,
    SearchSuggestions, ShelfItem, Song,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const TYPE_WORDS: &[&str] = &[
    "song",
    "single",
    "album",
    "ep",
    "video",
    "playlist",
    "artist",
    "podcast",
    "episode",
    "şarkı",
    "tekli",
    "albüm",
    "çalma listesi",
    "sanatçı",
];

fn obj_get<'a>(val: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    val?.as_object()?.get(key)
}

fn str_get<'a>(val: Option<&'a Value>, key: &str) -> Option<&'a str> {
    obj_get(val, key)?.as_str()
}

fn arr_get<'a>(val: Option<&'a Value>, key: &str) -> Option<&'a Vec<Value>> {
    obj_get(val, key)?.as_array()
}

/// Joins `runs[].text` or falls back to `simpleText`.
pub fn runs_text(val: Option<&Value>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    if let Some(simple) = v.get("simpleText").and_then(Value::as_str) {
        return simple.to_string();
    }
    if let Some(runs) = v.get("runs").and_then(Value::as_array) {
        let mut out = String::new();
        for r in runs {
            if let Some(t) = r.get("text").and_then(Value::as_str) {
                out.push_str(t);
            }
        }
        return out;
    }
    String::new()
}

/// Recursively collects every JSON object stored under a key named `renderer_name`.
pub fn collect_renderers<'a>(root: &'a Value, renderer_name: &str) -> Vec<&'a Value> {
    let mut out = Vec::new();
    fn walk<'a>(node: &'a Value, name: &str, out: &mut Vec<&'a Value>) {
        match node {
            Value::Object(map) => {
                for (k, v) in map {
                    if k == name && v.is_object() {
                        out.push(v);
                    }
                    walk(v, name, out);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    walk(item, name, out);
                }
            }
            _ => {}
        }
    }
    walk(root, renderer_name, &mut out);
    out
}

fn best_thumbnail(thumbnails: Option<&Vec<Value>>) -> Option<String> {
    let list = thumbnails?;
    list.iter()
        .filter_map(|t| {
            let url = t.get("url").and_then(Value::as_str)?;
            let w = t.get("width").and_then(Value::as_u64).unwrap_or(0);
            let h = t.get("height").and_then(Value::as_u64).unwrap_or(0);
            Some((w.max(h), url.to_string()))
        })
        .max_by_key(|(dim, _)| *dim)
        .map(|(_, url)| url)
}

fn is_not_square(thumbnails: Option<&Vec<Value>>) -> bool {
    let Some(list) = thumbnails else {
        return false;
    };
    list.last()
        .and_then(|t| {
            let w = t.get("width").and_then(Value::as_f64)?;
            let h = t.get("height").and_then(Value::as_f64)?;
            if h <= 0.0 {
                return None;
            }
            let ratio = w / h;
            Some(!(0.85..=1.15).contains(&ratio))
        })
        .unwrap_or(false)
}

fn has_explicit_badge(val: Option<&Value>) -> bool {
    fn walk(v: &Value) -> bool {
        match v {
            Value::String(s) => s == "MUSIC_EXPLICIT_BADGE",
            Value::Array(a) => a.iter().any(walk),
            Value::Object(m) => m.values().any(walk),
            _ => false,
        }
    }
    val.map(walk).unwrap_or(false)
}

fn is_duration_token(s: &str) -> bool {
    let parts: Vec<&str> = s.split(':').collect();
    (parts.len() == 2 || parts.len() == 3)
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

pub fn parse_duration_secs(text: &str) -> Option<u64> {
    let parts: Vec<u64> = text
        .split(':')
        .map(|p| p.trim().parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    match parts.as_slice() {
        [m, s] => Some(m * 60 + s),
        [h, m, s] => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

fn is_tally_token(s: &str) -> bool {
    let lower = s.to_lowercase();
    lower.contains("view")
        || lower.contains("play")
        || lower.contains("like")
        || lower.contains("beğeni")
        || lower.contains("monthly audience")
        || lower.contains("monthly listener")
        || lower.contains("aylık dinleyici")
        || lower.contains("izlenme")
        || lower.contains("dinleme")
        || lower.contains("görüntüleme")
        || lower.contains("subscriber")
        || lower.contains("abone")
}

/// Extracts artist credit from a card subtitle like `"Song • Chelsea Wolfe"`.
pub fn artist_from_subtitle(subtitle: &str) -> String {
    for part in subtitle.split(" • ").map(str::trim) {
        if part.is_empty() {
            continue;
        }
        let lower = part.to_lowercase();
        if TYPE_WORDS.contains(&lower.as_str())
            || is_duration_token(part)
            || is_tally_token(part)
            || (part.len() == 4 && part.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        return part.to_string();
    }
    subtitle.trim().to_string()
}

fn music_video_type(renderer: &Value) -> Option<&str> {
    let candidates = [
        obj_get(Some(renderer), "navigationEndpoint"),
        obj_get(
            obj_get(
                obj_get(Some(renderer), "overlay"),
                "musicItemThumbnailOverlayRenderer",
            ),
            "content",
        )
        .and_then(|c| obj_get(Some(c), "musicPlayButtonRenderer"))
        .and_then(|b| obj_get(Some(b), "playNavigationEndpoint")),
    ];
    for ep in candidates.into_iter().flatten() {
        if let Some(vt) = str_get(
            obj_get(
                obj_get(
                    obj_get(Some(ep), "watchEndpoint"),
                    "watchEndpointMusicSupportedConfigs",
                ),
                "watchEndpointMusicConfig",
            ),
            "musicVideoType",
        ) {
            return Some(vt);
        }
    }
    None
}

fn is_video_type(vt: Option<&str>, fallback_widescreen: bool) -> bool {
    match vt {
        Some("MUSIC_VIDEO_TYPE_ATV") => false,
        Some("MUSIC_VIDEO_TYPE_OMV") | Some("MUSIC_VIDEO_TYPE_UGC") => true,
        _ => fallback_widescreen,
    }
}

pub fn continuation_token(root: &Value) -> Option<String> {
    for item in collect_renderers(root, "continuationItemRenderer") {
        let ep = obj_get(Some(item), "continuationEndpoint");
        if let Some(t) = str_get(obj_get(ep, "continuationCommand"), "token") {
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
        if let Some(cmds) = arr_get(obj_get(ep, "commandExecutorCommand"), "commands") {
            for c in cmds {
                if let Some(t) = str_get(obj_get(Some(c), "continuationCommand"), "token") {
                    if !t.is_empty() {
                        return Some(t.to_string());
                    }
                }
            }
        }
    }
    for data in collect_renderers(root, "nextContinuationData") {
        if let Some(t) = str_get(Some(data), "continuation") {
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

pub fn parse_responsive_list_item(
    renderer: &Value,
    fallback_artist: Option<&str>,
    fallback_album_id: Option<&str>,
    fallback_album_name: Option<&str>,
    fallback_thumb: Option<&str>,
) -> Option<Song> {
    let video_id =
        str_get(obj_get(Some(renderer), "playlistItemData"), "videoId").or_else(|| {
            let overlay = obj_get(Some(renderer), "overlay");
            let content = obj_get(
                obj_get(overlay, "musicItemThumbnailOverlayRenderer"),
                "content",
            );
            let play_ep = obj_get(
                obj_get(content, "musicPlayButtonRenderer"),
                "playNavigationEndpoint",
            );
            str_get(obj_get(play_ep, "watchEndpoint"), "videoId")
        })?;

    let columns = arr_get(Some(renderer), "flexColumns")?;
    let title = runs_text(obj_get(
        obj_get(columns.first(), "musicResponsiveListItemFlexColumnRenderer"),
        "text",
    ));
    if title.is_empty() {
        return None;
    }

    let subtitle_runs = arr_get(
        obj_get(
            obj_get(columns.get(1), "musicResponsiveListItemFlexColumnRenderer"),
            "text",
        ),
        "runs",
    );
    let subtitle = runs_text(obj_get(
        obj_get(columns.get(1), "musicResponsiveListItemFlexColumnRenderer"),
        "text",
    ));

    let mut artist_id: Option<String> = None;
    let mut album_id: Option<String> = fallback_album_id.map(str::to_string);
    let mut album_name: Option<String> = fallback_album_name.map(str::to_string);
    let mut artist_names: Vec<String> = Vec::new();

    if let Some(runs) = subtitle_runs {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("");
            let browse = obj_get(obj_get(Some(run), "navigationEndpoint"), "browseEndpoint");
            let bid = str_get(browse, "browseId");
            let page_type = str_get(
                obj_get(
                    obj_get(browse, "browseEndpointContextSupportedConfigs"),
                    "browseEndpointContextMusicConfig",
                ),
                "pageType",
            );
            if let Some(id) = bid {
                if page_type == Some("MUSIC_PAGE_TYPE_ARTIST") || id.starts_with("UC") {
                    if artist_id.is_none() {
                        artist_id = Some(id.to_string());
                    }
                    if !text.trim().is_empty() {
                        artist_names.push(text.trim().to_string());
                    }
                } else if page_type == Some("MUSIC_PAGE_TYPE_ALBUM") || id.starts_with("MPRE") {
                    album_id = Some(id.to_string());
                    if !text.trim().is_empty() {
                        album_name = Some(text.trim().to_string());
                    }
                }
            }
        }
    }

    let parts: Vec<&str> = subtitle
        .split(" • ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    let duration_text = parts
        .last()
        .copied()
        .filter(|p| is_duration_token(p))
        .map(str::to_string)
        .or_else(|| {
            let fixed = arr_get(Some(renderer), "fixedColumns")?;
            fixed.iter().find_map(|c| {
                let t = runs_text(obj_get(
                    obj_get(Some(c), "musicResponsiveListItemFixedColumnRenderer"),
                    "text",
                ));
                if is_duration_token(t.trim()) {
                    Some(t.trim().to_string())
                } else {
                    None
                }
            })
        });

    let artist = if !artist_names.is_empty() {
        artist_names.join(", ")
    } else {
        let extracted = artist_from_subtitle(&subtitle);
        if !extracted.is_empty() && !is_duration_token(&extracted) {
            extracted
        } else {
            fallback_artist.unwrap_or("").to_string()
        }
    };

    let thumbs = arr_get(
        obj_get(
            obj_get(
                obj_get(Some(renderer), "thumbnail"),
                "musicThumbnailRenderer",
            ),
            "thumbnail",
        ),
        "thumbnails",
    );
    let thumbnail_url = best_thumbnail(thumbs).or_else(|| fallback_thumb.map(str::to_string));
    let widescreen = is_not_square(thumbs);
    let is_video = is_video_type(music_video_type(renderer), widescreen);
    let is_explicit = has_explicit_badge(obj_get(Some(renderer), "badges"));

    Some(Song {
        video_id: video_id.to_string(),
        title,
        artist,
        artist_id,
        album_id,
        album_name,
        thumbnail_url,
        duration_secs: duration_text.as_deref().and_then(parse_duration_secs),
        duration_text,
        is_explicit,
        is_video,
        local_path: None,
    })
}

pub fn parse_two_row_item(renderer: &Value) -> Option<ShelfItem> {
    let title = runs_text(obj_get(Some(renderer), "title"));
    if title.is_empty() {
        return None;
    }
    let ep = obj_get(Some(renderer), "navigationEndpoint");
    let raw_browse_id = str_get(obj_get(ep, "browseEndpoint"), "browseId");
    let video_id = str_get(obj_get(ep, "watchEndpoint"), "videoId")
        .or_else(|| raw_browse_id.and_then(|id| id.strip_prefix("MPED")))
        .map(str::to_string);
    let browse_id = raw_browse_id
        .filter(|id| !id.starts_with("MPED"))
        .map(str::to_string);

    let thumbs = arr_get(
        obj_get(
            obj_get(
                obj_get(Some(renderer), "thumbnailRenderer"),
                "musicThumbnailRenderer",
            ),
            "thumbnail",
        ),
        "thumbnails",
    );
    let subtitle = runs_text(obj_get(Some(renderer), "subtitle"));
    let widescreen = is_not_square(thumbs)
        || str_get(Some(renderer), "aspectRatio")
            .map(|a| a.contains("16_9"))
            .unwrap_or(false);
    let is_video = browse_id.is_none()
        && video_id.is_some()
        && is_video_type(music_video_type(renderer), widescreen);

    Some(ShelfItem {
        title,
        subtitle,
        thumbnail_url: best_thumbnail(thumbs),
        video_id,
        browse_id,
        is_video,
    })
}

fn parse_shelf_items(contents: &[Value]) -> Vec<ShelfItem> {
    let mut items = Vec::new();
    for entry in contents {
        if let Some(card) = obj_get(Some(entry), "musicTwoRowItemRenderer") {
            if let Some(item) = parse_two_row_item(card) {
                items.push(item);
            }
        } else if let Some(row) = obj_get(Some(entry), "musicResponsiveListItemRenderer") {
            if let Some(song) = parse_responsive_list_item(row, None, None, None, None) {
                items.push(ShelfItem {
                    title: song.title,
                    subtitle: song.artist,
                    thumbnail_url: song.thumbnail_url,
                    video_id: Some(song.video_id),
                    browse_id: None,
                    is_video: song.is_video,
                });
            }
        }
    }
    items
}

fn parse_sections_to_shelves(sections: &[Value]) -> Vec<HomeShelf> {
    let mut shelves = Vec::new();
    for section in sections {
        let shelf_obj = obj_get(Some(section), "musicCarouselShelfRenderer")
            .or_else(|| obj_get(Some(section), "musicShelfRenderer"));
        let Some(s) = shelf_obj else {
            continue;
        };
        let header = obj_get(Some(s), "header")
            .and_then(|h| obj_get(Some(h), "musicCarouselShelfBasicHeaderRenderer"));
        let title = header
            .map(|h| runs_text(obj_get(Some(h), "title")))
            .unwrap_or_else(|| runs_text(obj_get(Some(s), "title")));
        let subtitle = header
            .map(|h| runs_text(obj_get(Some(h), "strapline")))
            .filter(|t| !t.is_empty());
        let contents = arr_get(Some(s), "contents")
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let items = parse_shelf_items(contents);
        if !items.is_empty() {
            shelves.push(HomeShelf {
                title,
                subtitle,
                items,
            });
        }
    }
    shelves
}

/// Parses `FEmusic_home` (or continuation) into shelves, filter chips, and next continuation.
pub fn parse_home(root: &Value) -> HomeFeed {
    let section_list = obj_get(
        obj_get(
            obj_get(
                obj_get(
                    arr_get(
                        obj_get(
                            obj_get(Some(root), "contents"),
                            "singleColumnBrowseResultsRenderer",
                        ),
                        "tabs",
                    )
                    .and_then(|tabs| tabs.first()),
                    "tabRenderer",
                ),
                "content",
            ),
            "sectionListRenderer",
        ),
        "contents",
    )
    .and_then(Value::as_array)
    .or_else(|| {
        collect_renderers(root, "sectionListRenderer")
            .into_iter()
            .next()
            .and_then(|s| arr_get(Some(s), "contents"))
    })
    .or_else(|| {
        collect_renderers(root, "sectionListContinuation")
            .into_iter()
            .next()
            .and_then(|s| arr_get(Some(s), "contents"))
    });

    let shelves = section_list
        .map(|s| parse_sections_to_shelves(s))
        .unwrap_or_default();

    let mut chips = Vec::new();
    for cloud in collect_renderers(root, "chipCloudRenderer") {
        let Some(chip_arr) = arr_get(Some(cloud), "chips") else {
            continue;
        };
        for c in chip_arr {
            let Some(cr) = obj_get(Some(c), "chipCloudChipRenderer") else {
                continue;
            };
            let title = runs_text(obj_get(Some(cr), "text"));
            let ep = obj_get(obj_get(Some(cr), "navigationEndpoint"), "browseEndpoint");
            let Some(browse_id) = str_get(ep, "browseId") else {
                continue;
            };
            if browse_id == "FEmusic_home" && !title.is_empty() {
                chips.push(HomeChip {
                    title,
                    browse_id: browse_id.to_string(),
                    params: str_get(ep, "params").map(str::to_string),
                });
            }
        }
    }

    HomeFeed {
        shelves,
        chips,
        continuation: continuation_token(root),
    }
}

/// Parses YouTube Music search results into playable tracks and browsable entities.
pub fn parse_search(root: &Value) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    let mut seen_ids = HashSet::new();

    for card in collect_renderers(root, "musicCardShelfRenderer") {
        let title = runs_text(obj_get(Some(card), "title"));
        let subtitle = runs_text(obj_get(Some(card), "subtitle"));
        let thumbs = arr_get(
            obj_get(
                obj_get(obj_get(Some(card), "thumbnail"), "musicThumbnailRenderer"),
                "thumbnail",
            ),
            "thumbnails",
        );
        let thumbnail_url = best_thumbnail(thumbs);
        let ep = obj_get(obj_get(Some(card), "title"), "runs")
            .and_then(Value::as_array)
            .and_then(|runs| runs.first())
            .and_then(|r| obj_get(Some(r), "navigationEndpoint"));
        if let Some(vid) = str_get(obj_get(ep, "watchEndpoint"), "videoId") {
            if seen_ids.insert(format!("t:{vid}")) {
                hits.push(SearchHit::Track(Song {
                    video_id: vid.to_string(),
                    title,
                    artist: artist_from_subtitle(&subtitle),
                    artist_id: None,
                    album_id: None,
                    album_name: None,
                    thumbnail_url,
                    duration_text: None,
                    duration_secs: None,
                    is_explicit: false,
                    is_video: false,
                    local_path: None,
                }));
            }
        } else if let Some(bid) = str_get(obj_get(ep, "browseEndpoint"), "browseId") {
            if seen_ids.insert(format!("b:{bid}")) {
                hits.push(SearchHit::Browse {
                    browse_id: bid.to_string(),
                    title,
                    subtitle,
                    thumbnail_url,
                    kind: BrowseKind::from_browse_id(bid),
                });
            }
        }
    }

    for row in collect_renderers(root, "musicResponsiveListItemRenderer") {
        let nav_browse_id = str_get(
            obj_get(obj_get(Some(row), "navigationEndpoint"), "browseEndpoint"),
            "browseId",
        );
        if let Some(bid) = nav_browse_id {
            let columns = arr_get(Some(row), "flexColumns");
            let title = runs_text(obj_get(
                obj_get(
                    columns.and_then(|c| c.first()),
                    "musicResponsiveListItemFlexColumnRenderer",
                ),
                "text",
            ));
            let subtitle = runs_text(obj_get(
                obj_get(
                    columns.and_then(|c| c.get(1)),
                    "musicResponsiveListItemFlexColumnRenderer",
                ),
                "text",
            ));
            let thumbs = arr_get(
                obj_get(
                    obj_get(obj_get(Some(row), "thumbnail"), "musicThumbnailRenderer"),
                    "thumbnail",
                ),
                "thumbnails",
            );
            if !title.is_empty() && seen_ids.insert(format!("b:{bid}")) {
                hits.push(SearchHit::Browse {
                    browse_id: bid.to_string(),
                    title,
                    subtitle,
                    thumbnail_url: best_thumbnail(thumbs),
                    kind: BrowseKind::from_browse_id(bid),
                });
            }
            continue;
        }
        if let Some(song) = parse_responsive_list_item(row, None, None, None, None) {
            if seen_ids.insert(format!("t:{}", song.video_id)) {
                hits.push(SearchHit::Track(song));
            }
        }
    }

    hits
}

pub fn parse_search_suggestions(root: &Value) -> SearchSuggestions {
    let mut queries = Vec::new();
    for s in collect_renderers(root, "searchSuggestionRenderer") {
        let q = runs_text(obj_get(Some(s), "suggestion"));
        if !q.is_empty() && !queries.contains(&q) {
            queries.push(q);
        }
    }
    let hits = parse_search(root);
    SearchSuggestions { queries, hits }
}

/// Extracts the backing `VL...` playlist ID if an album page points to one.
pub fn extract_backing_playlist_id(root: &Value) -> Option<String> {
    for btn in collect_renderers(root, "musicPlayButtonRenderer") {
        let ep = obj_get(Some(btn), "playNavigationEndpoint");
        if let Some(pl) = str_get(obj_get(ep, "watchPlaylistEndpoint"), "playlistId") {
            return Some(if pl.starts_with("VL") {
                pl.to_string()
            } else {
                format!("VL{pl}")
            });
        }
        if let Some(pl) = str_get(obj_get(ep, "watchEndpoint"), "playlistId") {
            return Some(if pl.starts_with("VL") {
                pl.to_string()
            } else {
                format!("VL{pl}")
            });
        }
    }
    if let Some(canon) = str_get(
        obj_get(
            obj_get(Some(root), "microformat"),
            "microformatDataRenderer",
        ),
        "urlCanonical",
    ) {
        if let Ok(parsed) = url::Url::parse(canon) {
            if let Some((_, list)) = parsed.query_pairs().find(|(k, _)| k == "list") {
                return Some(if list.starts_with("VL") {
                    list.to_string()
                } else {
                    format!("VL{list}")
                });
            }
        }
    }
    None
}

pub fn parse_album_or_playlist(root: &Value, browse_id: &str) -> AlbumOrPlaylistPage {
    let header = collect_renderers(root, "musicResponsiveHeaderRenderer")
        .into_iter()
        .next()
        .or_else(|| {
            collect_renderers(root, "musicDetailHeaderRenderer")
                .into_iter()
                .next()
        });

    let title = header
        .map(|h| runs_text(obj_get(Some(h), "title")))
        .unwrap_or_default();
    let subtitle = header
        .map(|h| {
            let s = runs_text(obj_get(Some(h), "subtitle"));
            let second = runs_text(obj_get(Some(h), "secondSubtitle"));
            if second.is_empty() {
                s
            } else if s.is_empty() {
                second
            } else {
                format!("{s} • {second}")
            }
        })
        .unwrap_or_default();
    let description = header
        .map(|h| {
            let d = runs_text(obj_get(
                obj_get(
                    obj_get(Some(h), "description"),
                    "musicDescriptionShelfRenderer",
                ),
                "description",
            ));
            if d.is_empty() {
                runs_text(obj_get(Some(h), "description"))
            } else {
                d
            }
        })
        .filter(|d| !d.is_empty());

    let thumbs = header.and_then(|h| {
        arr_get(
            obj_get(
                obj_get(obj_get(Some(h), "thumbnail"), "musicThumbnailRenderer"),
                "thumbnail",
            ),
            "thumbnails",
        )
        .or_else(|| {
            arr_get(
                obj_get(
                    obj_get(
                        obj_get(Some(h), "thumbnail"),
                        "croppedSquareThumbnailRenderer",
                    ),
                    "thumbnail",
                ),
                "thumbnails",
            )
        })
    });
    let thumbnail_url = best_thumbnail(thumbs);

    let fallback_artist = header.and_then(|h| {
        let strap = runs_text(obj_get(Some(h), "straplineTextOne"));
        if !strap.is_empty() {
            Some(strap)
        } else {
            let sub = runs_text(obj_get(Some(h), "subtitle"));
            let a = artist_from_subtitle(&sub);
            (!a.is_empty()).then_some(a)
        }
    });
    let fallback_album_id = browse_id.starts_with("MPRE").then_some(browse_id);
    let fallback_album_name = browse_id.starts_with("MPRE").then_some(title.as_str());

    let track_containers: Vec<&Value> = collect_renderers(root, "musicPlaylistShelfRenderer")
        .into_iter()
        .chain(collect_renderers(root, "musicShelfRenderer"))
        .collect();

    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    for container in track_containers {
        if let Some(items) = arr_get(Some(container), "contents") {
            for entry in items {
                if let Some(row) = obj_get(Some(entry), "musicResponsiveListItemRenderer") {
                    if let Some(song) = parse_responsive_list_item(
                        row,
                        fallback_artist.as_deref(),
                        fallback_album_id,
                        fallback_album_name,
                        thumbnail_url.as_deref(),
                    ) {
                        if seen.insert(song.video_id.clone()) {
                            tracks.push(song);
                        }
                    }
                }
            }
        }
    }

    AlbumOrPlaylistPage {
        browse_id: browse_id.to_string(),
        title,
        subtitle,
        description,
        thumbnail_url,
        tracks,
        continuation: continuation_token(root),
    }
}

pub fn parse_artist_page(root: &Value, browse_id: &str) -> ArtistPage {
    let header = collect_renderers(root, "musicImmersiveHeaderRenderer")
        .into_iter()
        .next()
        .or_else(|| {
            collect_renderers(root, "musicVisualHeaderRenderer")
                .into_iter()
                .next()
        });

    let name = header
        .map(|h| runs_text(obj_get(Some(h), "title")))
        .unwrap_or_default();
    let description = header
        .map(|h| runs_text(obj_get(Some(h), "description")))
        .filter(|d| !d.is_empty());
    let monthly_listeners = header
        .map(|h| {
            let sub = obj_get(Some(h), "subscriptionButton")
                .and_then(|s| obj_get(Some(s), "subscribeButtonRenderer"));
            runs_text(obj_get(sub, "longSubscriberCountText"))
        })
        .filter(|s| !s.is_empty());
    let radio_playlist_id = header.and_then(|h| {
        let ep = obj_get(
            obj_get(obj_get(Some(h), "startRadioButton"), "buttonRenderer"),
            "navigationEndpoint",
        );
        str_get(obj_get(ep, "watchEndpoint"), "playlistId").map(str::to_string)
    });
    let thumbs = header.and_then(|h| {
        arr_get(
            obj_get(
                obj_get(obj_get(Some(h), "thumbnail"), "musicThumbnailRenderer"),
                "thumbnail",
            ),
            "thumbnails",
        )
    });
    let thumbnail_url = best_thumbnail(thumbs);

    let mut top_songs = Vec::new();
    for shelf in collect_renderers(root, "musicShelfRenderer") {
        if let Some(items) = arr_get(Some(shelf), "contents") {
            for entry in items {
                if let Some(row) = obj_get(Some(entry), "musicResponsiveListItemRenderer") {
                    if let Some(song) =
                        parse_responsive_list_item(row, Some(name.as_str()), None, None, None)
                    {
                        top_songs.push(song);
                    }
                }
            }
        }
        if !top_songs.is_empty() {
            break;
        }
    }

    let mut shelves = Vec::new();
    for carousel in collect_renderers(root, "musicCarouselShelfRenderer") {
        let header_obj = obj_get(Some(carousel), "header")
            .and_then(|h| obj_get(Some(h), "musicCarouselShelfBasicHeaderRenderer"));
        let title = header_obj
            .map(|h| runs_text(obj_get(Some(h), "title")))
            .unwrap_or_default();
        let contents = arr_get(Some(carousel), "contents")
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let items = parse_shelf_items(contents);
        if !items.is_empty() {
            shelves.push(HomeShelf {
                title,
                subtitle: None,
                items,
            });
        }
    }

    ArtistPage {
        browse_id: browse_id.to_string(),
        name,
        description,
        monthly_listeners,
        thumbnail_url,
        top_songs,
        shelves,
        radio_playlist_id,
    }
}

/// Locates the "Related" tab's `(browseId, params)` inside a YouTube Music `next` response.
/// Matches `MPTRt…` / `MUSIC_PAGE_TYPE_TRACK_RELATED` first for 100% locale independence.
pub fn parse_related_endpoint(next_response: &Value) -> Option<(String, Option<String>)> {
    let tabs = collect_renderers(next_response, "tabRenderer");
    if tabs.is_empty() {
        return None;
    }

    struct Candidate<'a> {
        title: String,
        browse_id: &'a str,
        params: Option<&'a str>,
        page_type: Option<&'a str>,
    }

    let candidates: Vec<Candidate<'_>> = tabs
        .into_iter()
        .filter_map(|tab| {
            let ep = obj_get(obj_get(Some(tab), "endpoint"), "browseEndpoint")?;
            let browse_id = str_get(Some(ep), "browseId")?.trim();
            if browse_id.is_empty() {
                return None;
            }
            let params = str_get(Some(ep), "params").filter(|s| !s.trim().is_empty());
            let page_type = str_get(
                obj_get(
                    obj_get(Some(ep), "browseEndpointContextSupportedConfigs"),
                    "browseEndpointContextMusicConfig",
                ),
                "pageType",
            );
            let title = str_get(Some(tab), "title").unwrap_or("").to_string();
            Some(Candidate {
                title,
                browse_id,
                params,
                page_type,
            })
        })
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let matched = candidates
        .iter()
        .find(|c| {
            c.browse_id.starts_with("MPTRt") || c.page_type == Some("MUSIC_PAGE_TYPE_TRACK_RELATED")
        })
        .or_else(|| {
            candidates
                .iter()
                .find(|c| c.title.eq_ignore_ascii_case("Related"))
        })
        .or_else(|| {
            candidates
                .iter()
                .rev()
                .find(|c| !c.browse_id.starts_with("MPLYt"))
        })?;

    Some((
        matched.browse_id.to_string(),
        matched.params.map(str::to_string),
    ))
}

/// Extracts the primary "You might also like" track shelf verbatim in YouTube Music's exact order.
pub fn parse_related_songs(browse_response: &Value) -> Vec<Song> {
    let sections = arr_get(
        obj_get(
            obj_get(Some(browse_response), "contents"),
            "sectionListRenderer",
        ),
        "contents",
    )
    .or_else(|| {
        let first_tab = arr_get(
            obj_get(
                obj_get(Some(browse_response), "contents"),
                "singleColumnBrowseResultsRenderer",
            ),
            "tabs",
        )?
        .first();
        arr_get(
            obj_get(
                obj_get(obj_get(first_tab, "tabRenderer"), "content"),
                "sectionListRenderer",
            ),
            "contents",
        )
    })
    .or_else(|| {
        collect_renderers(browse_response, "sectionListRenderer")
            .into_iter()
            .next()
            .and_then(|s| arr_get(Some(s), "contents"))
    });

    let Some(sections) = sections else {
        return Vec::new();
    };

    for section in sections {
        let contents = arr_get(
            obj_get(Some(section), "musicCarouselShelfRenderer"),
            "contents",
        )
        .or_else(|| arr_get(obj_get(Some(section), "musicShelfRenderer"), "contents"));
        let Some(items) = contents else {
            continue;
        };

        let mut ordered = Vec::new();
        let mut seen = HashSet::new();
        for item in items {
            let parsed = obj_get(Some(item), "musicResponsiveListItemRenderer")
                .and_then(|row| parse_responsive_list_item(row, None, None, None, None))
                .or_else(|| {
                    let card = parse_two_row_item(obj_get(Some(item), "musicTwoRowItemRenderer")?)?;
                    if card.browse_id.is_some() {
                        return None;
                    }
                    let vid = card.video_id?;
                    Some(Song {
                        video_id: vid,
                        title: card.title,
                        artist: artist_from_subtitle(&card.subtitle),
                        artist_id: None,
                        album_id: None,
                        album_name: None,
                        thumbnail_url: card.thumbnail_url,
                        duration_text: None,
                        duration_secs: None,
                        is_explicit: false,
                        is_video: card.is_video,
                        local_path: None,
                    })
                });
            if let Some(song) = parsed {
                if !song.video_id.is_empty()
                    && !song.title.is_empty()
                    && seen.insert(song.video_id.clone())
                {
                    ordered.push(song);
                }
            }
        }
        if !ordered.is_empty() {
            return ordered;
        }
    }
    Vec::new()
}

/// Parses `playlistPanelVideoRenderer` rows from a `next` watch queue response (`RDAMVM`).
pub fn parse_watch_queue(root: &Value) -> Vec<Song> {
    let mut out = Vec::new();
    let mut seen = HashMap::<String, ()>::new();

    for panel in collect_renderers(root, "playlistPanelVideoRenderer") {
        let Some(video_id) = str_get(Some(panel), "videoId") else {
            continue;
        };
        if seen.contains_key(video_id) {
            continue;
        }
        let title = runs_text(obj_get(Some(panel), "title"));
        if title.is_empty() {
            continue;
        }
        let byline = runs_text(obj_get(Some(panel), "longBylineText"))
            .if_empty_then(|| runs_text(obj_get(Some(panel), "shortBylineText")));
        let mut artist_id = None;
        let mut artist_from_run = None;
        let mut album_id = None;
        let mut album_name = None;
        if let Some(runs) = arr_get(obj_get(Some(panel), "longBylineText"), "runs") {
            for r in runs {
                let bid = str_get(
                    obj_get(obj_get(Some(r), "navigationEndpoint"), "browseEndpoint"),
                    "browseId",
                );
                let text = r.get("text").and_then(Value::as_str).unwrap_or("").trim();
                if let Some(id) = bid {
                    if id.starts_with("UC") && artist_id.is_none() {
                        artist_id = Some(id.to_string());
                        if !text.is_empty() {
                            artist_from_run = Some(text.to_string());
                        }
                    } else if id.starts_with("MPRE") && album_id.is_none() {
                        album_id = Some(id.to_string());
                        if !text.is_empty() {
                            album_name = Some(text.to_string());
                        }
                    }
                }
            }
        }
        let artist_name = artist_from_run.unwrap_or_else(|| artist_from_subtitle(&byline));
        let duration_text = Some(runs_text(obj_get(Some(panel), "lengthText")))
            .filter(|s| is_duration_token(s.trim()));
        let thumbs = arr_get(obj_get(Some(panel), "thumbnail"), "thumbnails");
        let is_video = is_video_type(music_video_type(panel), is_not_square(thumbs));
        let is_explicit = has_explicit_badge(obj_get(Some(panel), "badges"));

        seen.insert(video_id.to_string(), ());
        out.push(Song {
            video_id: video_id.to_string(),
            title,
            artist: artist_name,
            artist_id,
            album_id,
            album_name,
            thumbnail_url: best_thumbnail(thumbs),
            duration_secs: duration_text.as_deref().and_then(parse_duration_secs),
            duration_text,
            is_explicit,
            is_video,
            local_path: None,
        });
    }
    out
}

/// Extracts the Lyrics tab `(browseId, params)` from a `next` response.
pub fn parse_lyrics_endpoint(next_response: &Value) -> Option<(String, Option<String>)> {
    let tabs = collect_renderers(next_response, "tabRenderer");
    let matched = tabs.iter().find(|t| {
        let ep = obj_get(obj_get(Some(*t), "endpoint"), "browseEndpoint");
        let bid = str_get(ep, "browseId").unwrap_or("");
        let page_type = str_get(
            obj_get(
                obj_get(ep, "browseEndpointContextSupportedConfigs"),
                "browseEndpointContextMusicConfig",
            ),
            "pageType",
        );
        bid.starts_with("MPLYt")
            || page_type == Some("MUSIC_PAGE_TYPE_TRACK_LYRICS")
            || str_get(Some(*t), "title")
                .map(|title| title.eq_ignore_ascii_case("Lyrics"))
                .unwrap_or(false)
    })?;
    let ep = obj_get(obj_get(Some(*matched), "endpoint"), "browseEndpoint")?;
    let browse_id = str_get(Some(ep), "browseId")?;
    let params = str_get(Some(ep), "params").map(str::to_string);
    Some((browse_id.to_string(), params))
}

/// Parses signed-in YouTube Music profile metadata from `account/account_menu`.
pub fn parse_account_profile(root: &Value) -> Option<crate::models::AccountProfile> {
    let header = collect_renderers(root, "activeAccountHeaderRenderer")
        .into_iter()
        .next()?;
    let name = runs_text(obj_get(Some(header), "accountName"));
    if name.is_empty() {
        return None;
    }
    let handle = Some(runs_text(obj_get(Some(header), "channelHandle"))).filter(|s| !s.is_empty());
    let email = Some(runs_text(obj_get(Some(header), "email"))).filter(|s| !s.is_empty());
    let thumbs = arr_get(obj_get(Some(header), "accountPhoto"), "thumbnails");
    let avatar_url = best_thumbnail(thumbs);
    Some(crate::models::AccountProfile {
        name,
        handle,
        email,
        avatar_url,
        page_id: None,
    })
}

/// Parses grid/shelf cards from library pages (`FEmusic_liked_playlists`, albums, artists).
pub fn parse_library_items(root: &Value) -> Vec<ShelfItem> {
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for card in collect_renderers(root, "musicTwoRowItemRenderer") {
        let title = runs_text(obj_get(Some(card), "title"));
        if title.is_empty() {
            continue;
        }
        let subtitle = runs_text(obj_get(Some(card), "subtitle"));
        let nav = obj_get(Some(card), "navigationEndpoint");
        let browse_id = str_get(obj_get(nav, "browseEndpoint"), "browseId").map(str::to_string);
        let video_id = str_get(obj_get(nav, "watchEndpoint"), "videoId").map(str::to_string);
        let key = browse_id
            .as_deref()
            .or(video_id.as_deref())
            .unwrap_or(&title)
            .to_string();
        if !seen.insert(key) {
            continue;
        }
        let thumbs = arr_get(
            obj_get(
                obj_get(
                    obj_get(Some(card), "thumbnailRenderer"),
                    "musicThumbnailRenderer",
                ),
                "thumbnail",
            ),
            "thumbnails",
        );
        items.push(ShelfItem {
            title,
            subtitle,
            thumbnail_url: best_thumbnail(thumbs),
            video_id,
            browse_id,
            is_video: false,
        });
    }
    if items.is_empty() {
        for row in collect_renderers(root, "musicResponsiveListItemRenderer") {
            let nav = obj_get(Some(row), "navigationEndpoint");
            let Some(bid) = str_get(obj_get(nav, "browseEndpoint"), "browseId") else {
                continue;
            };
            if !seen.insert(bid.to_string()) {
                continue;
            }
            let title = row
                .get("flexColumns")
                .and_then(Value::as_array)
                .and_then(|cols| cols.first())
                .map(|c| {
                    runs_text(obj_get(
                        obj_get(Some(c), "musicResponsiveListItemFlexColumnRenderer"),
                        "text",
                    ))
                })
                .unwrap_or_default();
            if title.is_empty() {
                continue;
            }
            let subtitle = row
                .get("flexColumns")
                .and_then(Value::as_array)
                .and_then(|cols| cols.get(1))
                .map(|c| {
                    runs_text(obj_get(
                        obj_get(Some(c), "musicResponsiveListItemFlexColumnRenderer"),
                        "text",
                    ))
                })
                .unwrap_or_default();
            let thumbs = arr_get(
                obj_get(
                    obj_get(obj_get(Some(row), "thumbnail"), "musicThumbnailRenderer"),
                    "thumbnail",
                ),
                "thumbnails",
            );
            items.push(ShelfItem {
                title,
                subtitle,
                thumbnail_url: best_thumbnail(thumbs),
                video_id: None,
                browse_id: Some(bid.to_string()),
                is_video: false,
            });
        }
    }
    items
}

/// Parses song rows from `FEmusic_liked_videos`, `FEmusic_history`, or playlist continuations.
pub fn parse_library_songs(root: &Value) -> Vec<Song> {
    let mut songs = Vec::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for row in collect_renderers(root, "musicResponsiveListItemRenderer") {
        if let Some(song) = parse_responsive_list_item(row, None, None, None, None) {
            if seen.insert(song.video_id.clone()) {
                songs.push(song);
            }
        }
    }
    songs
}

/// Parses `musicNavigationButtonRenderer` tiles from `FEmusic_moods_and_genres`.
pub fn parse_mood_genres(root: &Value) -> Vec<crate::models::MoodGenreTile> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for btn in collect_renderers(root, "musicNavigationButtonRenderer") {
        let title = runs_text(obj_get(Some(btn), "buttonText"));
        if title.is_empty() {
            continue;
        }
        let ep = obj_get(obj_get(Some(btn), "clickCommand"), "browseEndpoint");
        let Some(browse_id) = str_get(ep, "browseId") else {
            continue;
        };
        let params = str_get(ep, "params").map(str::to_string);
        let key = format!("{browse_id}:{}", params.as_deref().unwrap_or(""));
        if !seen.insert(key) {
            continue;
        }
        let color_int = obj_get(Some(btn), "solid")
            .and_then(|s| s.get("leftStripeColor"))
            .and_then(Value::as_u64)
            .unwrap_or(0xFFFA2D48);
        let stripe_color_hex = format!("#{:06x}", color_int & 0x00FF_FFFF);
        out.push(crate::models::MoodGenreTile {
            title,
            browse_id: browse_id.to_string(),
            params,
            stripe_color_hex,
        });
    }
    out
}

trait StrExt {
    fn if_empty_then<F: FnOnce() -> String>(self, f: F) -> String;
}

impl StrExt for String {
    fn if_empty_then<F: FnOnce() -> String>(self, f: F) -> String {
        if self.is_empty() {
            f()
        } else {
            self
        }
    }
}
