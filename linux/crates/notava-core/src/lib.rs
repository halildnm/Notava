pub mod auth_import;
pub mod downloads;
pub mod i18n;
pub mod innertube;
pub mod listen_together;
pub mod local;
pub mod models;
pub mod scrobble;
pub mod storage;
pub mod stream;
pub mod updater;

pub use auth_import::{
    clear_cookie_secure, detect_default_browser, detect_installed_browsers,
    extract_cookie_from_paste, import_cookies_from_any_browser, import_cookies_from_browser,
    latest_cookie_db_mtime, load_cookie_secure, ordered_browsers_for_signin, save_cookie_secure,
    BrowserKind, YOUTUBE_MUSIC_LOGIN_URL,
};
pub use downloads::download_stream_to_dir;
pub use i18n::{strings, Lang, Strings};
pub use innertube::client::InnertubeClient;
pub use innertube::repo::YtMusicRepo;
pub use listen_together::{
    create_party, format_invite_link, join_party, parse_invite_input, JamEvent, JamHandle,
    PartyMember, DEFAULT_JAM_SERVER,
};
pub use local::{is_supported_audio_file, read_local_song, scan_music_folders};
pub use models::{
    AccountProfile, AlbumOrPlaylistPage, ArtistPage, BrowseKind, DownloadedTrack, HomeChip,
    HomeFeed, HomeShelf, LibrarySnapshot, LocalPlaylist, MoodGenreTile, NotavaBackup, ReplayStats,
    SearchFilter, SearchHit, SearchSuggestions, ShelfItem, Song, ThemeMode,
};
pub use scrobble::{lastfm_submit, listenbrainz_submit, update_discord_presence, ScrobbleConfig};
pub use storage::db::{AppDb, AppPaths};
pub use stream::proxy::StreamProxy;
pub use stream::ytdlp::{
    is_ytdlp_version_outdated, ResolvedStream, StreamResolveError, YtDlpResolver,
};
pub use updater::{
    check_for_update, download_and_verify_update, install_update_package, is_newer_version,
    manual_upgrade_command, spawn_restart_helper, LinuxPackageKind, UpdateInfo, CURRENT_VERSION,
};
