use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A playable track from YouTube Music or a local library file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    pub album_name: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration_text: Option<String>,
    pub duration_secs: Option<u64>,
    pub is_explicit: bool,
    pub is_video: bool,
    pub local_path: Option<PathBuf>,
}

impl Song {
    /// Returns true if `id` is a valid 11-character YouTube video ID.
    pub fn is_valid_yt_id(id: &str) -> bool {
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }

    pub fn has_yt_id(&self) -> bool {
        self.local_path.is_none() && Self::is_valid_yt_id(&self.video_id)
    }

    /// Returns a higher-resolution thumbnail URL suitable for the player screen.
    pub fn high_res_thumbnail(&self) -> Option<String> {
        let url = self.thumbnail_url.as_deref()?;
        if url.contains("lh3.googleusercontent.com") {
            if let Some(pos) = url.rfind("=w") {
                return Some(format!("{}=w544-h544-l90-rj", &url[..pos]));
            }
            if let Some(pos) = url.rfind("=s") {
                return Some(format!("{}=s544-rj", &url[..pos]));
            }
        }
        Some(url.to_string())
    }
}

/// A card displayed inside a home/artist carousel shelf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShelfItem {
    pub title: String,
    pub subtitle: String,
    pub thumbnail_url: Option<String>,
    pub video_id: Option<String>,
    pub browse_id: Option<String>,
    pub is_video: bool,
}

impl ShelfItem {
    pub fn into_song(self) -> Option<Song> {
        let video_id = self.video_id?;
        Some(Song {
            video_id,
            title: self.title,
            artist: crate::innertube::parser::artist_from_subtitle(&self.subtitle),
            artist_id: None,
            album_id: None,
            album_name: None,
            thumbnail_url: self.thumbnail_url,
            duration_text: None,
            duration_secs: None,
            is_explicit: false,
            is_video: self.is_video,
            local_path: None,
        })
    }
}

/// A horizontal shelf of items on Home or Artist pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeShelf {
    pub title: String,
    pub subtitle: Option<String>,
    pub items: Vec<ShelfItem>,
}

/// A mood/topic filter chip shown across the top of Home.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeChip {
    pub title: String,
    pub browse_id: String,
    pub params: Option<String>,
}

/// Parsed response for `FEmusic_home`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeFeed {
    pub shelves: Vec<HomeShelf>,
    pub chips: Vec<HomeChip>,
    pub continuation: Option<String>,
}

/// YouTube Music search category filters with exact `params` tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchFilter {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl SearchFilter {
    pub fn params(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Songs => Some("EgWKAQIIAWoKEAkQChAFEAMQBA=="),
            Self::Videos => Some("EgWKAQIQAWoKEAkQChAFEAMQBA=="),
            Self::Albums => Some("EgWKAQIYAWoKEAkQChAFEAMQBA=="),
            Self::Artists => Some("EgWKAQIgAWoKEAkQChAFEAMQBA=="),
            Self::Playlists => Some("EgWKAQIoAWoKEAkQChAFEAMQBA=="),
        }
    }
}

/// Kind of browsable YouTube Music entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrowseKind {
    Album,
    Playlist,
    Artist,
    Other,
}

impl BrowseKind {
    pub fn from_browse_id(id: &str) -> Self {
        if id.starts_with("MPRE") || id.starts_with("OLAK") {
            Self::Album
        } else if id.starts_with("UC") {
            Self::Artist
        } else if id.starts_with("VL") || id.starts_with("PL") || id.starts_with("RD") {
            Self::Playlist
        } else {
            Self::Other
        }
    }
}

/// A search result row (track or browsable album/artist/playlist).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchHit {
    Track(Song),
    Browse {
        browse_id: String,
        title: String,
        subtitle: String,
        thumbnail_url: Option<String>,
        kind: BrowseKind,
    },
}

/// Typeahead response from `music/get_search_suggestions`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSuggestions {
    pub queries: Vec<String>,
    pub hits: Vec<SearchHit>,
}

/// Album or playlist detail page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumOrPlaylistPage {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub description: Option<String>,
    pub thumbnail_url: Option<String>,
    pub tracks: Vec<Song>,
    pub continuation: Option<String>,
}

/// Artist detail page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistPage {
    pub browse_id: String,
    pub name: String,
    pub description: Option<String>,
    pub monthly_listeners: Option<String>,
    pub thumbnail_url: Option<String>,
    pub top_songs: Vec<Song>,
    pub shelves: Vec<HomeShelf>,
    pub radio_playlist_id: Option<String>,
}
