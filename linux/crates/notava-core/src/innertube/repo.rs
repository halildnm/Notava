use crate::innertube::client::InnertubeClient;
use crate::innertube::parser;
use crate::models::{
    AlbumOrPlaylistPage, ArtistPage, HomeFeed, SearchFilter, SearchHit, SearchSuggestions, Song,
};
use anyhow::Result;
use lru::LruCache;
use serde_json::Value;
use std::future::Future;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use tracing::warn;

const RELATED_CACHE_MAX: usize = 60;

struct RelatedCacheEntry {
    cookie: Option<String>,
    songs: Vec<Song>,
}

/// High-level YouTube Music repository with cookie-scoped LRU caching for Related tracks.
#[derive(Clone)]
pub struct YtMusicRepo {
    client: InnertubeClient,
    related_cache: Arc<Mutex<LruCache<String, RelatedCacheEntry>>>,
}

impl YtMusicRepo {
    pub fn new(client: InnertubeClient) -> Self {
        let cap = NonZeroUsize::new(RELATED_CACHE_MAX).expect("non-zero");
        Self {
            client,
            related_cache: Arc::new(Mutex::new(LruCache::new(cap))),
        }
    }

    pub fn client(&self) -> &InnertubeClient {
        &self.client
    }

    pub fn cache_key(song: &Song) -> String {
        if song.has_yt_id() {
            format!("yt:{}", song.video_id)
        } else {
            let artist = song
                .artist
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            let title = song
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            format!("local:{artist}|{title}")
        }
    }

    pub fn cached_related_tracks(&self, song: &Song) -> Option<Vec<Song>> {
        let key = Self::cache_key(song);
        let cookie = self.client.cookie_snapshot();
        let mut guard = self.related_cache.lock().ok()?;
        let entry = guard.get(&key)?;
        (entry.cookie == cookie).then(|| entry.songs.clone())
    }

    pub async fn home(&self, params: Option<&str>) -> Result<HomeFeed> {
        let raw = self.client.browse("FEmusic_home", params).await?;
        Ok(parser::parse_home(&raw))
    }

    pub async fn home_continuation(&self, token: &str) -> Result<HomeFeed> {
        let raw = self.client.browse_continuation(token).await?;
        Ok(parser::parse_home(&raw))
    }

    pub async fn search(&self, query: &str, filter: SearchFilter) -> Result<Vec<SearchHit>> {
        let raw = self.client.search(query, filter.params()).await?;
        Ok(parser::parse_search(&raw))
    }

    pub async fn search_suggestions(&self, input: &str) -> Result<SearchSuggestions> {
        let raw = self.client.search_suggestions(input).await?;
        Ok(parser::parse_search_suggestions(&raw))
    }

    pub async fn album_or_playlist(&self, browse_id: &str) -> Result<AlbumOrPlaylistPage> {
        let raw = self.client.browse(browse_id, None).await?;
        let mut page = parser::parse_album_or_playlist(&raw, browse_id);
        if browse_id.starts_with("MPRE") {
            if let Some(pl_id) = parser::extract_backing_playlist_id(&raw) {
                if let Ok(pl_raw) = self.client.browse(&pl_id, None).await {
                    let pl_page = parser::parse_album_or_playlist(&pl_raw, &pl_id);
                    if pl_page.tracks.len() >= page.tracks.len() && !pl_page.tracks.is_empty() {
                        page.tracks = pl_page.tracks;
                        page.continuation = pl_page.continuation;
                    }
                }
            }
        }
        Ok(page)
    }

    pub async fn artist(&self, browse_id: &str) -> Result<ArtistPage> {
        let raw = self.client.browse(browse_id, None).await?;
        Ok(parser::parse_artist_page(&raw, browse_id))
    }

    pub async fn mood_browse(&self, browse_id: &str, params: Option<&str>) -> Result<HomeFeed> {
        let raw = self.client.browse(browse_id, params).await?;
        Ok(parser::parse_home(&raw))
    }

    pub async fn album_or_playlist_continuation(&self, token: &str) -> Result<AlbumOrPlaylistPage> {
        let raw = self.client.browse_continuation(token).await?;
        Ok(parser::parse_album_or_playlist(&raw, ""))
    }

    pub async fn account_profile(&self) -> Result<Option<crate::models::AccountProfile>> {
        let raw = self.client.account_menu().await?;
        Ok(parser::parse_account_profile(&raw))
    }

    pub async fn explore(&self) -> Result<HomeFeed> {
        let (exp_res, charts_res, new_res) = tokio::join!(
            self.client.browse("FEmusic_explore", None),
            self.client.browse("FEmusic_charts", None),
            self.client.browse("FEmusic_new_releases", None),
        );
        let mut shelves = Vec::new();
        let mut seen_titles = std::collections::HashSet::new();
        for raw in [exp_res, new_res, charts_res].into_iter().flatten() {
            let feed = parser::parse_home(&raw);
            for shelf in feed.shelves {
                if !shelf.items.is_empty() && seen_titles.insert(shelf.title.clone()) {
                    shelves.push(shelf);
                }
            }
        }
        Ok(HomeFeed {
            shelves,
            chips: Vec::new(),
            continuation: None,
        })
    }

    pub async fn moods_and_genres(&self) -> Result<Vec<crate::models::MoodGenreTile>> {
        let raw = self.client.browse("FEmusic_moods_and_genres", None).await?;
        Ok(parser::parse_mood_genres(&raw))
    }

    pub async fn library_liked_songs(&self) -> Result<Vec<Song>> {
        let raw = self.client.browse("FEmusic_liked_videos", None).await?;
        Ok(parser::parse_library_songs(&raw))
    }

    pub async fn library_playlists(&self) -> Result<Vec<crate::models::ShelfItem>> {
        let raw = self.client.browse("FEmusic_liked_playlists", None).await?;
        Ok(parser::parse_library_items(&raw))
    }

    pub async fn library_albums(&self) -> Result<Vec<crate::models::ShelfItem>> {
        let raw = self.client.browse("FEmusic_liked_albums", None).await?;
        Ok(parser::parse_library_items(&raw))
    }

    pub async fn library_artists(&self) -> Result<Vec<crate::models::ShelfItem>> {
        let raw = self
            .client
            .browse("FEmusic_library_corpus_track_artists", None)
            .await?;
        Ok(parser::parse_library_items(&raw))
    }

    pub async fn library_history(&self) -> Result<Vec<Song>> {
        let raw = self.client.browse("FEmusic_history", None).await?;
        Ok(parser::parse_library_songs(&raw))
    }

    pub async fn like_song(&self, video_id: &str, like: bool) -> Result<()> {
        let _ = self.client.like_video(video_id, like).await?;
        Ok(())
    }

    pub async fn save_playlist(&self, playlist_id: &str, save: bool) -> Result<()> {
        let _ = self.client.save_playlist(playlist_id, save).await?;
        Ok(())
    }

    pub async fn subscribe_artist(&self, channel_id: &str, subscribe: bool) -> Result<()> {
        let _ = self.client.subscribe_channel(channel_id, subscribe).await?;
        Ok(())
    }

    pub async fn create_playlist(
        &self,
        title: &str,
        description: &str,
        video_ids: &[String],
    ) -> Result<Option<String>> {
        let raw = self
            .client
            .create_playlist(title, description, video_ids)
            .await?;
        Ok(raw
            .get("playlistId")
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    pub async fn add_to_playlist(&self, playlist_id: &str, video_ids: &[String]) -> Result<()> {
        let _ = self.client.add_to_playlist(playlist_id, video_ids).await?;
        Ok(())
    }

    /// Loads YouTube Music's `RDAMVM` watch queue (used for autoplay/chain radio).
    pub async fn radio_tracks(&self, video_id: &str, limit: usize) -> Result<Vec<Song>> {
        let pl = format!("RDAMVM{video_id}");
        let raw = self.client.next(video_id, Some(&pl)).await?;
        let songs = parser::parse_watch_queue(&raw)
            .into_iter()
            .filter(|s| s.video_id != video_id)
            .take(limit)
            .collect();
        Ok(songs)
    }

    /// Pure YouTube Music "You might also like" recommendations:
    /// 1. `next(RDAMVM{vid})` -> locale-independent `MPTRt` Related tab -> `browse` verbatim.
    /// 2. Falls back to the `RDAMVM` queue inside that same `next` JSON only if missing/failed.
    /// 3. Resolves local tracks via YouTube Music `SONGS` search.
    /// 4. Caches in a 60-entry cookie-aware LRU; network failures are never cached.
    pub async fn related_tracks(&self, song: &Song) -> Result<Vec<Song>> {
        let client = self.client.clone();
        self.related_tracks_with(
            song,
            client.cookie_snapshot(),
            |query| {
                let c = client.clone();
                async move {
                    let raw = c.search(&query, SearchFilter::Songs.params()).await?;
                    Ok(parser::parse_search(&raw)
                        .into_iter()
                        .find_map(|hit| match hit {
                            SearchHit::Track(s) if Song::is_valid_yt_id(&s.video_id) => {
                                Some(s.video_id)
                            }
                            _ => None,
                        }))
                }
            },
            |vid| {
                let c = client.clone();
                async move { c.next(&vid, Some(&format!("RDAMVM{vid}"))).await }
            },
            |bid, params| {
                let c = client.clone();
                async move { c.browse(&bid, params.as_deref()).await }
            },
        )
        .await
    }

    pub async fn related_tracks_with<FS, SFut, FN, NFut, FB, BFut>(
        &self,
        song: &Song,
        cookie: Option<String>,
        search_video_id: FS,
        fetch_next: FN,
        fetch_browse: FB,
    ) -> Result<Vec<Song>>
    where
        FS: FnOnce(String) -> SFut,
        SFut: Future<Output = Result<Option<String>>>,
        FN: FnOnce(String) -> NFut,
        NFut: Future<Output = Result<Value>>,
        FB: FnOnce(String, Option<String>) -> BFut,
        BFut: Future<Output = Result<Value>>,
    {
        let key = Self::cache_key(song);
        if let Ok(mut guard) = self.related_cache.lock() {
            if let Some(entry) = guard.get(&key) {
                if entry.cookie == cookie {
                    return Ok(entry.songs.clone());
                }
            }
        }

        let target_vid = if song.has_yt_id() {
            song.video_id.clone()
        } else {
            let query = [song.artist.trim(), song.title.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if query.is_empty() {
                return Ok(Vec::new());
            }
            match search_video_id(query).await? {
                Some(vid) if Song::is_valid_yt_id(&vid) => vid,
                _ => return Ok(Vec::new()),
            }
        };

        let next_json = fetch_next(target_vid.clone()).await?;
        let from_related_tab =
            if let Some((bid, params)) = parser::parse_related_endpoint(&next_json) {
                match fetch_browse(bid.clone(), params).await {
                    Ok(browse_json) => parser::parse_related_songs(&browse_json),
                    Err(e) => {
                        warn!("related browse {bid} failed; falling back to RDAMVM: {e}");
                        Vec::new()
                    }
                }
            } else {
                Vec::new()
            };

        let mut seen = std::collections::HashSet::new();
        let source = if from_related_tab.is_empty() {
            parser::parse_watch_queue(&next_json)
        } else {
            from_related_tab
        };
        let resolved: Vec<Song> = source
            .into_iter()
            .filter(|s| s.video_id != target_vid && seen.insert(s.video_id.clone()))
            .collect();

        if !resolved.is_empty() {
            if let Ok(mut guard) = self.related_cache.lock() {
                guard.put(
                    key,
                    RelatedCacheEntry {
                        cookie,
                        songs: resolved.clone(),
                    },
                );
            }
        }
        Ok(resolved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn make_song(id: &str, title: &str, artist: &str) -> Song {
        Song {
            video_id: id.into(),
            title: title.into(),
            artist: artist.into(),
            artist_id: None,
            album_id: None,
            album_name: None,
            thumbnail_url: None,
            duration_text: None,
            duration_secs: None,
            is_explicit: false,
            is_video: false,
            local_path: None,
        }
    }

    fn track_row(id: &str, title: &str, artist: &str) -> Value {
        json!({
            "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": id },
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": title }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": artist }] } } }
                ]
            }
        })
    }

    fn next_with_related_and_queue(related_id: Option<&str>, queue_ids: &[(&str, &str)]) -> Value {
        let mut tabs = vec![
            json!({
                "tabRenderer": {
                    "title": "Sıradaki",
                    "content": {
                        "musicQueueRenderer": {
                            "content": {
                                "playlistPanelRenderer": {
                                    "contents": queue_ids.iter().map(|(id, t)| json!({
                                        "playlistPanelVideoRenderer": {
                                            "videoId": id,
                                            "title": { "runs": [{ "text": t }] },
                                            "longBylineText": { "runs": [{ "text": "Artist • Album • 2024" }] }
                                        }
                                    })).collect::<Vec<_>>()
                                }
                            }
                        }
                    }
                }
            }),
            json!({
                "tabRenderer": {
                    "title": "Şarkı Sözleri",
                    "endpoint": {
                        "browseEndpoint": {
                            "browseId": "MPLYt_12345",
                            "browseEndpointContextSupportedConfigs": {
                                "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_TRACK_LYRICS" }
                            }
                        }
                    }
                }
            }),
        ];
        if let Some(rid) = related_id {
            tabs.push(json!({
                "tabRenderer": {
                    "title": "İlgili",
                    "endpoint": {
                        "browseEndpoint": {
                            "browseId": rid,
                            "params": "wAEB",
                            "browseEndpointContextSupportedConfigs": {
                                "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_TRACK_RELATED" }
                            }
                        }
                    }
                }
            }));
        }
        json!({
            "contents": {
                "singleColumnMusicWatchNextResultsRenderer": {
                    "tabbedRenderer": {
                        "watchNextTabbedResultsRenderer": { "tabs": tabs }
                    }
                }
            }
        })
    }

    #[test]
    fn parse_related_endpoint_handles_turkish_and_skips_lyrics() {
        let next = next_with_related_and_queue(Some("MPTRt_seed1"), &[]);
        assert_eq!(
            parser::parse_related_endpoint(&next),
            Some(("MPTRt_seed1".into(), Some("wAEB".into())))
        );
        let missing = next_with_related_and_queue(None, &[]);
        assert_eq!(parser::parse_related_endpoint(&missing), None);
    }

    #[test]
    fn parse_related_songs_supports_both_shapes_and_ignores_non_song_cards() {
        let direct = json!({
            "contents": {
                "sectionListRenderer": {
                    "contents": [
                        {
                            "musicCarouselShelfRenderer": {
                                "contents": [
                                    {
                                        "musicTwoRowItemRenderer": {
                                            "title": { "runs": [{ "text": "Album Card" }] },
                                            "subtitle": { "runs": [{ "text": "Album • Artist" }] },
                                            "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_999" } }
                                        }
                                    }
                                ]
                            }
                        },
                        {
                            "musicCarouselShelfRenderer": {
                                "contents": [
                                    track_row("vid00000002", "Second", "B"),
                                    track_row("vid00000001", "First", "A")
                                ]
                            }
                        },
                        {
                            "musicCarouselShelfRenderer": {
                                "contents": [track_row("vid99999999", "Ignored Later Shelf", "Z")]
                            }
                        }
                    ]
                }
            }
        });
        let songs = parser::parse_related_songs(&direct);
        assert_eq!(
            songs
                .iter()
                .map(|s| s.video_id.as_str())
                .collect::<Vec<_>>(),
            vec!["vid00000002", "vid00000001"]
        );

        let tabbed = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [track_row("tab00000001", "TabTrack", "X")]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        assert_eq!(
            parser::parse_related_songs(&tabbed)[0].video_id,
            "tab00000001"
        );
    }

    #[tokio::test]
    async fn related_tracks_caches_invalidates_cookie_and_falls_back_to_rdamvm() {
        let client = InnertubeClient::new(crate::i18n::Lang::Tr).unwrap();
        let repo = YtMusicRepo::new(client);
        let seed = make_song("seed0000001", "Deli Eylül", "Hüsnü Arkan");
        let calls = Arc::new(AtomicUsize::new(0));

        let browse_ok = json!({
            "contents": {
                "sectionListRenderer": {
                    "contents": [{
                        "musicCarouselShelfRenderer": {
                            "contents": [
                                track_row("seed0000001", "Deli Eylül", "Hüsnü Arkan"),
                                track_row("rel00000002", "Herkes Gibisin", "Ezginin Günlüğü"),
                                track_row("rel00000001", "Aşkı Gördüm", "Hüsnü Arkan")
                            ]
                        }
                    }]
                }
            }
        });

        let c1 = calls.clone();
        let first = repo
            .related_tracks_with(
                &seed,
                Some("A".into()),
                |_| async { panic!("should not search") },
                |_| {
                    c1.fetch_add(1, Ordering::SeqCst);
                    async { Ok(next_with_related_and_queue(Some("MPTRt_seed1"), &[])) }
                },
                |_, _| {
                    let b = browse_ok.clone();
                    async move { Ok(b) }
                },
            )
            .await
            .unwrap();
        assert_eq!(
            first
                .iter()
                .map(|s| s.video_id.as_str())
                .collect::<Vec<_>>(),
            vec!["rel00000002", "rel00000001"]
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Cache hit with same cookie
        let cached = repo
            .related_tracks_with(
                &seed,
                Some("A".into()),
                |_| async { panic!("cache hit") },
                |_| async { panic!("cache hit") },
                |_, _| async { panic!("cache hit") },
            )
            .await
            .unwrap();
        assert_eq!(cached, first);

        // Cookie change invalidates cache + browse error triggers RDAMVM fallback
        let fallback_next = next_with_related_and_queue(
            Some("MPTRt_broken"),
            &[("seed0000001", "Seed"), ("rdamvm00001", "Fallback Track")],
        );
        let fallback = repo
            .related_tracks_with(
                &seed,
                Some("B".into()),
                |_| async { panic!("should not search") },
                |_| async { Ok(fallback_next.clone()) },
                |_, _| async { Err(anyhow!("browse offline")) },
            )
            .await
            .unwrap();
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].video_id, "rdamvm00001");
    }

    #[tokio::test]
    async fn related_tracks_does_not_cache_network_errors() {
        let client = InnertubeClient::new(crate::i18n::Lang::En).unwrap();
        let repo = YtMusicRepo::new(client);
        let local = Song {
            local_path: Some("/tmp/song.flac".into()),
            ..make_song("local:1", "Midnight City", "M83")
        };

        let err = repo
            .related_tracks_with(
                &local,
                None,
                |q| async move {
                    assert_eq!(q, "M83 Midnight City");
                    Ok(Some("dX3k_QDnzHE".into()))
                },
                |_| async { Err(anyhow!("network down")) },
                |_, _| async { panic!("unreachable") },
            )
            .await;
        assert!(err.is_err());
        assert!(repo.cached_related_tracks(&local).is_none());
    }
}
