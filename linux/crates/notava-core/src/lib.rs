pub mod i18n;
pub mod innertube;
pub mod models;
pub mod storage;
pub mod stream;
pub mod updater;

pub use i18n::{strings, Lang, Strings};
pub use innertube::client::InnertubeClient;
pub use innertube::repo::YtMusicRepo;
pub use models::{
    AlbumOrPlaylistPage, ArtistPage, BrowseKind, HomeChip, HomeFeed, HomeShelf, SearchFilter,
    SearchHit, SearchSuggestions, ShelfItem, Song,
};
pub use storage::db::{AppDb, AppPaths};
pub use stream::proxy::StreamProxy;
pub use stream::ytdlp::{ResolvedStream, StreamResolveError, YtDlpResolver};
pub use updater::{
    check_for_update, download_and_verify_update, install_update_package, is_newer_version,
    manual_upgrade_command, LinuxPackageKind, UpdateInfo, CURRENT_VERSION,
};
