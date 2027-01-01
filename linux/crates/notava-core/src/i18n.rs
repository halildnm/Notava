use serde::{Deserialize, Serialize};

/// Supported UI languages for Notava Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    /// Detects language from `LC_ALL`, `LC_MESSAGES`, or `LANG`.
    pub fn detect_system() -> Self {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(var) {
                let lower = val.trim().to_ascii_lowercase();
                if lower.starts_with("tr") {
                    return Self::Tr;
                }
                if !lower.is_empty() && lower != "c" && lower != "posix" {
                    return Self::En;
                }
            }
        }
        Self::En
    }

    pub fn from_setting(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "tr" => Self::Tr,
            "en" => Self::En,
            _ => Self::detect_system(),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
        }
    }

    pub fn hl(self) -> &'static str {
        self.code()
    }

    pub fn accept_language(self) -> &'static str {
        match self {
            Self::Tr => "tr,tr-TR;q=0.9,en-US;q=0.7,en;q=0.6",
            Self::En => "en-US,en;q=0.9",
        }
    }
}

/// Complete localized string table for Notava Linux (TR / EN).
#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub app_name: &'static str,
    pub nav_home: &'static str,
    pub nav_search: &'static str,
    pub nav_settings: &'static str,
    pub nav_library_soon: &'static str,
    pub nav_ai_dj_soon: &'static str,
    pub phase_badge_p2: &'static str,
    pub phase_badge_p3: &'static str,
    pub search_placeholder: &'static str,
    pub filter_all: &'static str,
    pub filter_songs: &'static str,
    pub filter_videos: &'static str,
    pub filter_albums: &'static str,
    pub filter_artists: &'static str,
    pub filter_playlists: &'static str,
    pub home_loading: &'static str,
    pub home_error: &'static str,
    pub home_empty: &'static str,
    pub search_empty_prompt: &'static str,
    pub search_no_results: &'static str,
    pub search_error: &'static str,
    pub retry: &'static str,
    pub back: &'static str,
    pub play_all: &'static str,
    pub shuffle: &'static str,
    pub radio: &'static str,
    pub top_songs: &'static str,
    pub tracks: &'static str,
    pub monthly_listeners: &'static str,
    pub tab_lyrics: &'static str,
    pub tab_queue: &'static str,
    pub tab_related: &'static str,
    pub you_might_also_like: &'static str,
    pub related_loading: &'static str,
    pub related_empty: &'static str,
    pub related_error: &'static str,
    pub lyrics_loading: &'static str,
    pub lyrics_empty: &'static str,
    pub lyrics_source_prefix: &'static str,
    pub queue_empty: &'static str,
    pub play_next: &'static str,
    pub add_to_queue: &'static str,
    pub open_album: &'static str,
    pub open_artist: &'static str,
    pub remove_from_queue: &'static str,
    pub move_up: &'static str,
    pub move_down: &'static str,
    pub nothing_playing: &'static str,
    pub pick_a_track: &'static str,
    pub loading_stream: &'static str,
    pub mini_player: &'static str,
    pub mini_window_title: &'static str,
    pub expand_player: &'static str,
    pub show_window: &'static str,
    pub hide_window: &'static str,
    pub play_pause: &'static str,
    pub previous: &'static str,
    pub next: &'static str,
    pub quit: &'static str,
    pub repeat: &'static str,
    pub volume: &'static str,
    pub close_player: &'static str,
    pub settings_general: &'static str,
    pub settings_language: &'static str,
    pub settings_lang_auto: &'static str,
    pub settings_lang_tr: &'static str,
    pub settings_lang_en: &'static str,
    pub settings_tray: &'static str,
    pub settings_tray_sub: &'static str,
    pub settings_diagnostics: &'static str,
    pub settings_ytdlp: &'static str,
    pub settings_ytdlp_ok: &'static str,
    pub settings_ytdlp_missing: &'static str,
    pub settings_audio_backend: &'static str,
    pub settings_shortcuts: &'static str,
    pub settings_shortcuts_btn: &'static str,
    pub settings_about: &'static str,
    pub settings_about_sub: &'static str,
    pub settings_roadmap: &'static str,
    pub settings_roadmap_sub: &'static str,
    pub sc_play_pause: &'static str,
    pub sc_search: &'static str,
    pub sc_lyrics: &'static str,
    pub sc_related: &'static str,
    pub sc_mini: &'static str,
    pub sc_seek: &'static str,
    pub sc_prev_next: &'static str,
    pub sc_volume: &'static str,
    pub sc_close: &'static str,
    pub ytdlp_missing_banner: &'static str,
    pub added_play_next: &'static str,
    pub added_queue: &'static str,
    pub stream_error_prefix: &'static str,
    pub artist_label: &'static str,
    pub album_label: &'static str,
    pub playlist_label: &'static str,
}

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::Tr => &TR_STRINGS,
        Lang::En => &EN_STRINGS,
    }
}

static TR_STRINGS: Strings = Strings {
    app_name: "Notava",
    nav_home: "Ana Sayfa",
    nav_search: "Arama",
    nav_settings: "Ayarlar",
    nav_library_soon: "Kütüphane",
    nav_ai_dj_soon: "AI DJ",
    phase_badge_p2: "Faz 2",
    phase_badge_p3: "Faz 3",
    search_placeholder: "Şarkı, sanatçı, albüm veya liste ara…",
    filter_all: "Tümü",
    filter_songs: "Şarkılar",
    filter_videos: "Videolar",
    filter_albums: "Albümler",
    filter_artists: "Sanatçılar",
    filter_playlists: "Listeler",
    home_loading: "YouTube Music akışı yükleniyor…",
    home_error: "Ana sayfa yüklenemedi. İnternet bağlantını kontrol edip tekrar dene.",
    home_empty: "Gösterilecek içerik bulunamadı.",
    search_empty_prompt: "Aramak için şarkı veya sanatçı adı yaz.",
    search_no_results: "Eşleşen sonuç bulunamadı.",
    search_error: "Arama sırasında bir hata oluştu.",
    retry: "Tekrar dene",
    back: "Geri",
    play_all: "Tümünü çal",
    shuffle: "Karıştır",
    radio: "Radyo",
    top_songs: "Popüler şarkılar",
    tracks: "Parçalar",
    monthly_listeners: "aylık dinleyici",
    tab_lyrics: "Sözler",
    tab_queue: "Sıra",
    tab_related: "Benzerleri",
    you_might_also_like: "Bunları da beğenebilirsin",
    related_loading: "Öneriler yükleniyor…",
    related_empty: "Bu parça için öneri bulunamadı.",
    related_error: "Öneriler yüklenemedi.",
    lyrics_loading: "Şarkı sözleri aranıyor…",
    lyrics_empty: "Bu şarkı için söz bulunamadı.",
    lyrics_source_prefix: "Kaynak:",
    queue_empty: "Çalma sırası boş.",
    play_next: "Sırada çal",
    add_to_queue: "Sıraya ekle",
    open_album: "Albüme git",
    open_artist: "Sanatçıya git",
    remove_from_queue: "Sıradan kaldır",
    move_up: "Yukarı taşı",
    move_down: "Aşağı taşı",
    nothing_playing: "Bir şey çalmıyor",
    pick_a_track: "Ana Sayfa veya Arama'dan bir şarkı seç",
    loading_stream: "Akış hazırlanıyor…",
    mini_player: "Kompakt Mini Oynatıcı",
    mini_window_title: "Notava Mini",
    expand_player: "Oynatıcıyı aç",
    show_window: "Notava'yı göster",
    hide_window: "Tepsiye küçült",
    play_pause: "Oynat / Duraklat",
    previous: "Önceki",
    next: "Sonraki",
    quit: "Çıkış",
    repeat: "Tekrarla",
    volume: "Ses",
    close_player: "Oynatıcıyı kapat",
    settings_general: "Genel",
    settings_language: "Dil",
    settings_lang_auto: "Sistem (Otomatik)",
    settings_lang_tr: "Türkçe",
    settings_lang_en: "English",
    settings_tray: "Kapatınca sistem tepsisine küçült",
    settings_tray_sub: "Pencere kapatıldığında müzik arka planda çalmaya devam eder",
    settings_diagnostics: "Sistem ve Tanılama",
    settings_ytdlp: "yt-dlp akış çözücü",
    settings_ytdlp_ok: "Hazır",
    settings_ytdlp_missing: "Bulunamadı — Fedora: sudo dnf install yt-dlp | Arch: sudo pacman -S yt-dlp",
    settings_audio_backend: "Ses motoru",
    settings_shortcuts: "Klavye Kısayolları",
    settings_shortcuts_btn: "Kısayolları göster",
    settings_about: "Notava Linux v1.0.0-alpha.1.1",
    settings_about_sub: "Rust + GTK4 / Libadwaita + libmpv · GPL-3.0-only",
    settings_roadmap: "Yaklaşan Fazlar",
    settings_roadmap_sub: "Faz 2: Google girişi, Kütüphane, Yerel dosyalar, İndirme ve EQ · Faz 3: Ollama/Gemini AI, Genius & AI DJ",
    sc_play_pause: "Oynat / Duraklat",
    sc_search: "Aramaya odaklan",
    sc_lyrics: "Sözleri aç",
    sc_related: "Bunları da beğenebilirsin",
    sc_mini: "Kompakt Mini Oynatıcı",
    sc_seek: "5 saniye ileri / geri",
    sc_prev_next: "Önceki / Sonraki parça",
    sc_volume: "Ses artır / azalt",
    sc_close: "Tam ekran oynatıcıyı kapat",
    ytdlp_missing_banner: "Akış çalmak için yt-dlp gerekli (Fedora: sudo dnf install yt-dlp · Arch: sudo pacman -S yt-dlp)",
    added_play_next: "Sıradaki parça olarak eklendi",
    added_queue: "Sıranın sonuna eklendi",
    stream_error_prefix: "Akış hatası:",
    artist_label: "Sanatçı",
    album_label: "Albüm",
    playlist_label: "Çalma listesi",
};

static EN_STRINGS: Strings = Strings {
    app_name: "Notava",
    nav_home: "Home",
    nav_search: "Search",
    nav_settings: "Settings",
    nav_library_soon: "Library",
    nav_ai_dj_soon: "AI DJ",
    phase_badge_p2: "Phase 2",
    phase_badge_p3: "Phase 3",
    search_placeholder: "Search songs, artists, albums, or playlists…",
    filter_all: "All",
    filter_songs: "Songs",
    filter_videos: "Videos",
    filter_albums: "Albums",
    filter_artists: "Artists",
    filter_playlists: "Playlists",
    home_loading: "Loading YouTube Music feed…",
    home_error: "Could not load Home. Check your connection and try again.",
    home_empty: "No shelves available right now.",
    search_empty_prompt: "Type a song or artist name to search.",
    search_no_results: "No matching results found.",
    search_error: "Search failed.",
    retry: "Retry",
    back: "Back",
    play_all: "Play all",
    shuffle: "Shuffle",
    radio: "Radio",
    top_songs: "Top songs",
    tracks: "Tracks",
    monthly_listeners: "monthly listeners",
    tab_lyrics: "Lyrics",
    tab_queue: "Queue",
    tab_related: "Related",
    you_might_also_like: "You might also like",
    related_loading: "Loading suggestions…",
    related_empty: "No suggestions found for this track.",
    related_error: "Could not load suggestions.",
    lyrics_loading: "Searching for lyrics…",
    lyrics_empty: "No lyrics found for this track.",
    lyrics_source_prefix: "Source:",
    queue_empty: "The playback queue is empty.",
    play_next: "Play next",
    add_to_queue: "Add to queue",
    open_album: "Go to album",
    open_artist: "Go to artist",
    remove_from_queue: "Remove from queue",
    move_up: "Move up",
    move_down: "Move down",
    nothing_playing: "Nothing playing",
    pick_a_track: "Pick a song from Home or Search",
    loading_stream: "Preparing stream…",
    mini_player: "Compact Mini Player",
    mini_window_title: "Notava Mini",
    expand_player: "Open player",
    show_window: "Show Notava",
    hide_window: "Minimize to tray",
    play_pause: "Play / Pause",
    previous: "Previous",
    next: "Next",
    quit: "Quit",
    repeat: "Repeat",
    volume: "Volume",
    close_player: "Close player",
    settings_general: "General",
    settings_language: "Language",
    settings_lang_auto: "System (Auto)",
    settings_lang_tr: "Türkçe",
    settings_lang_en: "English",
    settings_tray: "Minimize to system tray on close",
    settings_tray_sub: "Keep playing music in the background when the window is closed",
    settings_diagnostics: "System & Diagnostics",
    settings_ytdlp: "yt-dlp stream resolver",
    settings_ytdlp_ok: "Ready",
    settings_ytdlp_missing: "Missing — Fedora: sudo dnf install yt-dlp | Arch: sudo pacman -S yt-dlp",
    settings_audio_backend: "Audio engine",
    settings_shortcuts: "Keyboard Shortcuts",
    settings_shortcuts_btn: "Show shortcuts",
    settings_about: "Notava Linux v1.0.0-alpha.1.1",
    settings_about_sub: "Rust + GTK4 / Libadwaita + libmpv · GPL-3.0-only",
    settings_roadmap: "Upcoming Phases",
    settings_roadmap_sub: "Phase 2: Google login, Library, Local files, Downloads & EQ · Phase 3: Ollama/Gemini AI, Genius & AI DJ",
    sc_play_pause: "Play / Pause",
    sc_search: "Focus search",
    sc_lyrics: "Open lyrics",
    sc_related: "You might also like",
    sc_mini: "Compact Mini Player",
    sc_seek: "Seek ±5 seconds",
    sc_prev_next: "Previous / Next track",
    sc_volume: "Volume up / down",
    sc_close: "Close full-screen player",
    ytdlp_missing_banner: "yt-dlp is required to stream audio (Fedora: sudo dnf install yt-dlp · Arch: sudo pacman -S yt-dlp)",
    added_play_next: "Queued to play next",
    added_queue: "Added to queue",
    stream_error_prefix: "Stream error:",
    artist_label: "Artist",
    album_label: "Album",
    playlist_label: "Playlist",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tr_and_en_tables_are_populated() {
        let tr = strings(Lang::Tr);
        let en = strings(Lang::En);
        assert_eq!(tr.you_might_also_like, "Bunları da beğenebilirsin");
        assert_eq!(en.you_might_also_like, "You might also like");
        assert!(!tr.ytdlp_missing_banner.is_empty());
        assert!(!en.ytdlp_missing_banner.is_empty());
    }
}
