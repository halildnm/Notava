use crate::platform::mpris::{MprisHandle, MprisUpdate};
use crate::platform::tray::TrayHandle;
use crate::ui::artwork::ArtworkLoader;
use notava_ai::{
    detect_ollama_models, test_connection, AiConfig, AiDjResult, AiEngine, AiProviderKind,
    ArtistAiReport, SongAiReport,
};
use notava_audio::{AudioCommand, MpvEngine, PlaybackQueue, PlaybackSnapshot, RepeatMode};
use notava_core::{
    check_for_update, clear_cookie_secure, create_party, detect_default_browser,
    download_and_verify_update, download_stream_to_dir, extract_cookie_from_paste,
    format_invite_link, import_cookies_from_any_browser, import_cookies_from_browser,
    install_update_package, join_party, latest_cookie_db_mtime, listenbrainz_submit,
    load_cookie_secure, manual_upgrade_command, ordered_browsers_for_signin, parse_invite_input,
    read_local_song, save_cookie_secure, scan_music_folders, spawn_restart_helper, strings,
    update_discord_presence, AccountProfile, AlbumOrPlaylistPage, AppDb, AppPaths, ArtistPage,
    BrowserKind, HomeFeed, InnertubeClient, JamEvent, JamHandle, Lang, LibrarySnapshot,
    MoodGenreTile, PartyMember, ReplayStats, SearchFilter, SearchHit, SearchSuggestions, Song,
    StreamProxy, StreamResolveError, ThemeMode, UpdateInfo, YtDlpResolver, YtMusicRepo,
};
use notava_lyrics::{fetch_genius_annotations, GeniusAnnotation, LyricsRepository, LyricsResult};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tracing::{error, warn};

/// Commands emitted from GTK4 UI widgets, keyboard shortcuts, MPRIS2, System Tray, or CLI open.
#[derive(Debug, Clone)]
pub enum UiCommand {
    LoadHome {
        params: Option<String>,
    },
    LoadHomeMore(String),
    LoadExplore,
    OpenMoodBrowse {
        browse_id: String,
        params: Option<String>,
    },
    LoadLibrary,
    LoadReplay,
    Search {
        query: String,
        filter: SearchFilter,
    },
    ClearSearchHistory,
    FetchSuggestions(String),
    OpenAlbumOrPlaylist(String),
    OpenLocalPlaylist(String),
    LoadDetailMore(String),
    OpenArtist(String),
    PlayTracks {
        songs: Vec<Song>,
        start_index: usize,
    },
    PlaySongWithRadio(Song),
    PlayLocalFile(PathBuf),
    PlayVideoId(String),
    PlayNext(Song),
    AddToQueue(Song),
    ToggleLike(Song),
    DownloadSong(Song),
    SavePlaylistToAccount(String),
    SubscribeArtist(String),
    CreatePlaylist(String),
    SaveMixAsPlaylist {
        title: String,
        songs: Vec<Song>,
    },
    ScanLocalMusic,
    AddLocalFolder(PathBuf),
    JumpToQueueIndex(usize),
    #[allow(dead_code)]
    MoveQueueItem {
        from: usize,
        to: usize,
    },
    RemoveQueueItem(usize),
    TogglePause,
    Pause,
    Resume,
    StopPlayback,
    Next,
    Previous,
    SeekAbsolute(f64),
    SeekRelative(f64),
    SetVolume(f64),
    SetShuffle(bool),
    ToggleShuffle,
    SetRepeat(RepeatMode),
    CycleRepeat,
    SetEqualizer {
        enabled: bool,
        bands_db: [f64; 7],
        balance: f64,
        loudness_norm: bool,
    },
    SetSpeed(f64),
    SetSleepTimer(i64),
    LoadRelated(Song),
    LoadLyrics(Song),
    RequestSongAiReport {
        song: Song,
        lyrics_snippet: Option<String>,
    },
    RequestArtistAiReport(ArtistPage),
    ExplainLyricLine {
        song: Song,
        line: String,
    },
    RunAiDj {
        prompt: String,
        seed: Option<Song>,
    },
    OpenAiDjWithSeed(Song),
    OpenEqualizer,
    SaveAiConfig(AiConfig),
    DetectOllama,
    TestAiConnection,
    AccountStartBrowserLogin,
    AccountCompleteBrowserLogin,
    AccountCancelBrowserLogin,
    AccountImportBrowser(BrowserKind),
    AccountPasteCookie(String),
    AccountSignOut,
    ExportBackup(PathBuf),
    ImportBackup(PathBuf),
    JamCreate {
        server: String,
        display_name: String,
    },
    JamJoin {
        server: String,
        code_or_link: String,
        display_name: String,
    },
    JamLeave,
    SetThemeMode(ThemeMode),
    SetReduceAnimations(bool),
    SetNotificationsEnabled(bool),
    SetDiscordRpc(bool),
    SetListenBrainzToken(String),
    CheckYtDlp,
    CheckForUpdates {
        manual: bool,
    },
    InstallUpdate(UpdateInfo),
    RestartApp,
    SetLanguageSetting(String),
    SetMinimizeToTray(bool),
    SetWindowVisible(bool),
    ToggleMiniWindow,
    ToggleMainWindow,
    ShowMainWindow,
    Quit,
}

/// Events delivered back onto the GTK4 main loop.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum UiEvent {
    HomeLoading,
    HomeLoaded {
        feed: HomeFeed,
        active_params: Option<String>,
    },
    HomeFailed(String),
    ExploreLoaded {
        feed: HomeFeed,
        moods: Vec<MoodGenreTile>,
    },
    LibraryLoaded(LibrarySnapshot),
    ReplayLoaded(ReplayStats),
    SearchLoading,
    SearchLoaded {
        query: String,
        filter: SearchFilter,
        hits: Vec<SearchHit>,
        recent: Vec<String>,
    },
    SearchFailed(String),
    RecentSearchesUpdated(Vec<String>),
    SuggestionsLoaded(SearchSuggestions),
    DetailLoading,
    AlbumOrPlaylistLoaded(AlbumOrPlaylistPage),
    AlbumOrPlaylistAppended(AlbumOrPlaylistPage),
    ArtistLoaded(ArtistPage),
    DetailFailed(String),
    ArtistAiReportLoaded(ArtistAiReport),
    SongAiReportLoaded(SongAiReport),
    AiDjLoading,
    AiDjLoaded {
        plan: AiDjResult,
        songs: Vec<Song>,
    },
    OpenAiDjWithSeed(Song),
    OpenEqualizer,
    AiStatus(String),
    AccountBrowserLoginWaiting {
        active: bool,
        open_url: bool,
        browser_name: Option<String>,
    },
    AccountChanged {
        profile: Option<AccountProfile>,
        signed_in: bool,
    },
    LikeStatusChanged {
        video_id: String,
        liked: bool,
    },
    JamConnected {
        code: String,
        invite_link: String,
        is_host: bool,
    },
    JamMembers(Vec<PartyMember>),
    JamDisconnected,
    TrackChanged {
        song: Option<Song>,
        queue: Vec<Song>,
        current_index: Option<usize>,
        liked: bool,
    },
    QueueUpdated {
        queue: Vec<Song>,
        current_index: Option<usize>,
        shuffle: bool,
        repeat: RepeatMode,
    },
    PlaybackUpdated(PlaybackSnapshot),
    StreamLoading(bool),
    StreamError(String),
    YtDlpStatus(Result<String, String>),
    UpdateChecking,
    UpdateAvailable(UpdateInfo),
    UpdateUpToDate {
        manual: bool,
    },
    UpdateProgress(String),
    UpdateInstalled(String),
    UpdateFailed {
        message: String,
        fallback_cmd: Option<String>,
        release_url: String,
    },
    RelatedLoading(String),
    RelatedLoaded {
        video_id: String,
        songs: Vec<Song>,
    },
    RelatedFailed {
        video_id: String,
        error: String,
    },
    LyricsLoading(String),
    LyricsLoaded {
        video_id: String,
        lyrics: Option<LyricsResult>,
    },
    GeniusLoaded {
        video_id: String,
        annotations: Vec<GeniusAnnotation>,
    },
    DesktopNotify {
        title: String,
        body: String,
    },
    Toast(String),
    ThemeModeChanged(ThemeMode),
    ReduceAnimationsChanged(bool),
    LanguageChanged(Lang),
    MinimizeToTrayChanged(bool),
    ToggleMiniWindow,
    ToggleMainWindow,
    ShowMainWindow,
    Quit,
}

pub struct AppBackend {
    pub rt: tokio::runtime::Handle,
    pub db: AppDb,
    pub paths: AppPaths,
    pub repo: YtMusicRepo,
    pub ytdlp: YtDlpResolver,
    pub proxy: StreamProxy,
    pub cache_dir: PathBuf,
    pub lyrics: LyricsRepository,
    pub artwork: ArtworkLoader,
    pub mpv: MpvEngine,
    pub queue: Arc<Mutex<PlaybackQueue>>,
    pub mpris: MprisHandle,
    pub tray: TrayHandle,
    pub event_tx: async_channel::Sender<UiEvent>,
    pub lang: Arc<Mutex<Lang>>,
    window_visible: AtomicBool,
    play_gen: Arc<Mutex<u64>>,
    last_ended_nonce: Arc<Mutex<u64>>,
    last_error_nonce: Arc<Mutex<u64>>,
    retried_play_gen: Arc<Mutex<u64>>,
    active_stream_url: Arc<Mutex<Option<(u64, String, String)>>>,
    prefetched_next_id: Arc<Mutex<Option<String>>>,
    account_profile: Arc<Mutex<Option<AccountProfile>>>,
    login_poll_gen: Arc<AtomicU64>,
    ai_config: Arc<Mutex<AiConfig>>,
    sleep_end_at: Arc<Mutex<Option<std::time::Instant>>>,
    sleep_end_track: AtomicBool,
    jam_handle: Arc<Mutex<Option<JamHandle>>>,
    last_home_feed: Arc<Mutex<Option<HomeFeed>>>,
    last_detail_page: Arc<Mutex<Option<AlbumOrPlaylistPage>>>,
    scrobbled_vid: Arc<Mutex<Option<String>>>,
}

impl AppBackend {
    pub fn start(
        rt: tokio::runtime::Handle,
        cmd_tx: async_channel::Sender<UiCommand>,
        event_tx: async_channel::Sender<UiEvent>,
    ) -> anyhow::Result<Arc<Self>> {
        let paths = AppPaths::resolve();
        paths.ensure_dirs()?;
        let db = AppDb::open(&paths.db_path)?;

        let lang_setting = db
            .get_setting("language")
            .unwrap_or_else(|| "auto".to_string());
        let initial_lang = Lang::from_setting(&lang_setting);
        let initial_vol = db.get_f64("volume", 85.0);

        let innertube = InnertubeClient::new(initial_lang)?;
        let ytdlp = YtDlpResolver::new();
        if let Some(cookie) = load_cookie_secure(&paths.cookie_path) {
            innertube.set_cookie(Some(cookie.clone()));
            ytdlp.set_cookie_header(Some(cookie));
        }

        let repo = YtMusicRepo::new(innertube.clone());
        let lyrics = LyricsRepository::new(innertube);
        let proxy = StreamProxy::start(&rt)?;
        let artwork = ArtworkLoader::new(paths.artwork_cache_dir.clone());
        let mpv = MpvEngine::start(initial_vol)?;

        let mut initial_queue = db
            .load_queue_json()
            .and_then(|j| serde_json::from_str::<PlaybackQueue>(&j).ok())
            .unwrap_or_default();
        initial_queue.sanitize();
        let queue = Arc::new(Mutex::new(initial_queue));

        let ai_config = Arc::new(Mutex::new(load_ai_config(&db)));
        let mpris = MprisHandle::spawn(cmd_tx.clone());
        let tray = TrayHandle::spawn(&rt, initial_lang, cmd_tx);

        let backend = Arc::new(Self {
            rt: rt.clone(),
            db,
            cache_dir: paths.cache_dir.clone(),
            paths,
            repo,
            ytdlp,
            proxy,
            lyrics,
            artwork,
            mpv,
            queue,
            mpris,
            tray,
            event_tx,
            lang: Arc::new(Mutex::new(initial_lang)),
            window_visible: AtomicBool::new(true),
            play_gen: Arc::new(Mutex::new(0)),
            last_ended_nonce: Arc::new(Mutex::new(0)),
            last_error_nonce: Arc::new(Mutex::new(0)),
            retried_play_gen: Arc::new(Mutex::new(0)),
            active_stream_url: Arc::new(Mutex::new(None)),
            prefetched_next_id: Arc::new(Mutex::new(None)),
            account_profile: Arc::new(Mutex::new(None)),
            login_poll_gen: Arc::new(AtomicU64::new(0)),
            ai_config,
            sleep_end_at: Arc::new(Mutex::new(None)),
            sleep_end_track: AtomicBool::new(false),
            jam_handle: Arc::new(Mutex::new(None)),
            last_home_feed: Arc::new(Mutex::new(None)),
            last_detail_page: Arc::new(Mutex::new(None)),
            scrobbled_vid: Arc::new(Mutex::new(None)),
        });

        // Apply saved EQ settings if enabled
        if backend.db.get_bool("eq_enabled", false) {
            let bands = load_eq_bands(&backend.db);
            let balance = backend.db.get_f64("eq_balance", 0.0);
            let loudnorm = backend.db.get_bool("loudness_norm", false);
            backend.mpv.send(AudioCommand::SetEqualizer {
                enabled: true,
                bands_db: bands,
                balance,
                loudness_norm: loudnorm,
            });
        }

        // Load account profile if cookies exist
        if backend.repo.client().is_signed_in() {
            let b = backend.clone();
            rt.spawn(async move {
                if let Ok(Some(profile)) = b.repo.account_profile().await {
                    if let Ok(mut g) = b.account_profile.lock() {
                        *g = Some(profile.clone());
                    }
                    b.emit(UiEvent::AccountChanged {
                        profile: Some(profile),
                        signed_in: true,
                    });
                } else {
                    b.emit(UiEvent::AccountChanged {
                        profile: None,
                        signed_in: true,
                    });
                }
            });
        }

        // Bridge libmpv playback snapshots to GTK4 UI + MPRIS2 + Tray + Scrobbling + Discord RPC + Sleep Timer
        let b = backend.clone();
        rt.spawn(async move {
            let mut rx = b.mpv.subscribe();
            let mut last_playing = false;
            loop {
                let snap = rx.borrow_and_update().clone();
                b.mpris.send(MprisUpdate::Snapshot(snap.clone()));

                // Sleep timer countdown check
                let expired = b
                    .sleep_end_at
                    .lock()
                    .ok()
                    .map(|mut g| {
                        if let Some(deadline) = *g {
                            if std::time::Instant::now() >= deadline {
                                *g = None;
                                return true;
                            }
                        }
                        false
                    })
                    .unwrap_or(false);
                if expired {
                    b.mpv.send(AudioCommand::Pause);
                    b.emit(UiEvent::Toast("Sleep timer paused playback".into()));
                }

                if snap.playing != last_playing {
                    last_playing = snap.playing;
                    b.refresh_tray(snap.playing);
                    if b.db.get_bool("discord_rpc", false) {
                        let song = b.current_song();
                        std::thread::spawn(move || {
                            update_discord_presence(song.as_ref(), snap.playing);
                        });
                    }
                }

                // ListenBrainz scrobble after 50% or 240s
                if snap.playing && snap.duration_secs > 30.0 {
                    let threshold = (snap.duration_secs * 0.5).min(240.0);
                    if snap.position_secs >= threshold {
                        if let Some(song) = b.current_song() {
                            let should_scrobble = {
                                let mut sv = b.scrobbled_vid.lock().expect("scrobble lock");
                                if sv.as_deref() != Some(song.video_id.as_str()) {
                                    *sv = Some(song.video_id.clone());
                                    true
                                } else {
                                    false
                                }
                            };
                            if should_scrobble {
                                let token = b.db.get_setting("listenbrainz_token").unwrap_or_default();
                                if !token.trim().is_empty() {
                                    tokio::spawn(async move {
                                        let _ = listenbrainz_submit(&token, &song, false).await;
                                    });
                                }
                            }
                        }
                    }
                }

                // Deterministic prefetch near the end of track (no shuffle storm!)
                if snap.duration_secs > 15.0 && snap.duration_secs - snap.position_secs <= 12.0 {
                    b.maybe_prefetch_next();
                }

                // Track EOF advancement
                let ended = {
                    let mut last = b.last_ended_nonce.lock().expect("nonce lock");
                    if snap.track_ended_nonce > *last {
                        *last = snap.track_ended_nonce;
                        true
                    } else {
                        false
                    }
                };
                if ended {
                    if b.sleep_end_track.swap(false, Ordering::SeqCst) {
                        b.mpv.send(AudioCommand::Pause);
                    } else {
                        b.advance_track(true);
                    }
                }

                // Gate error handling on error_nonce
                let new_error = {
                    let mut last = b.last_error_nonce.lock().expect("error nonce lock");
                    if snap.error_nonce > *last {
                        *last = snap.error_nonce;
                        snap.error.clone()
                    } else {
                        None
                    }
                };
                if let Some(err) = new_error {
                    let cur_gen = b.current_play_gen();
                    let active = b
                        .active_stream_url
                        .lock()
                        .ok()
                        .and_then(|g| g.clone())
                        .filter(|(g, _, _)| *g == cur_gen);
                    let current_song = b.current_song();

                    let should_retry = if let (Some((_, ref vid, _)), Some(ref song)) =
                        (&active, &current_song)
                    {
                        if song.local_path.is_none() && song.video_id == *vid {
                            let mut retried = b.retried_play_gen.lock().expect("retried lock");
                            if *retried != cur_gen {
                                *retried = cur_gen;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    };

                    if should_retry {
                        if let (Some((_, vid, failed_url)), Some(song)) = (active, current_song) {
                            warn!(
                                "Playback failed for {vid} ({err}); retrying with fresh stream fallback"
                            );
                            b.ytdlp.invalidate(&vid);
                            b.start_song_with_exclusion(song, cur_gen, Some(failed_url));
                        }
                    } else {
                        let msg = format!(
                            "{} {err}",
                            strings(b.current_lang()).stream_error_prefix
                        );
                        let _ = b.event_tx.send(UiEvent::StreamError(msg)).await;
                    }
                }
                let _ = b.event_tx.send(UiEvent::PlaybackUpdated(snap)).await;

                if rx.changed().await.is_err() {
                    break;
                }
            }
        });

        Ok(backend)
    }

    pub fn current_lang(&self) -> Lang {
        self.lang.lock().map(|g| *g).unwrap_or(Lang::En)
    }

    pub fn theme_mode(&self) -> ThemeMode {
        self.db
            .get_setting("theme_mode")
            .map(|s| ThemeMode::from_setting(&s))
            .unwrap_or(ThemeMode::Dark)
    }

    pub fn reduce_animations(&self) -> bool {
        self.db.get_bool("reduce_animations", false)
    }

    pub fn minimize_to_tray(&self) -> bool {
        self.db.get_bool("minimize_to_tray", true)
    }

    pub fn notifications_enabled(&self) -> bool {
        self.db.get_bool("notifications_enabled", true)
    }

    pub fn ai_config(&self) -> AiConfig {
        self.ai_config.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn current_song(&self) -> Option<Song> {
        self.queue
            .lock()
            .ok()
            .and_then(|q| q.current_track().cloned())
    }

    fn refresh_tray(&self, playing: bool) {
        let title = self
            .current_song()
            .map(|s| format!("{} — {}", s.title, s.artist))
            .unwrap_or_else(|| "Notava".into());
        let visible = self.window_visible.load(Ordering::Relaxed);
        self.tray.update_state(&self.rt, playing, visible, title);
    }

    fn persist_queue(&self) {
        if let Ok(q) = self.queue.lock() {
            if let Ok(json) = serde_json::to_string(&*q) {
                let _ = self.db.save_queue_json(&json);
            }
        }
    }

    fn emit(&self, ev: UiEvent) {
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let _ = tx.send(ev).await;
        });
    }

    fn emit_queue(&self) {
        if let Ok(q) = self.queue.lock() {
            self.emit(UiEvent::QueueUpdated {
                queue: q.tracks().to_vec(),
                current_index: q.current_index(),
                shuffle: q.shuffle(),
                repeat: q.repeat(),
            });
            self.mpris.send(MprisUpdate::Shuffle(q.shuffle()));
            self.mpris.send(MprisUpdate::Repeat(q.repeat()));
        }
        self.persist_queue();
    }

    fn next_play_gen(&self) -> u64 {
        let mut g = self.play_gen.lock().expect("play_gen lock");
        *g += 1;
        *g
    }

    fn current_play_gen(&self) -> u64 {
        self.play_gen.lock().map(|g| *g).unwrap_or(0)
    }

    fn start_song(self: &Arc<Self>, mut song: Song) {
        // Automatically serve offline download if available
        if song.local_path.is_none() {
            if let Some(local) = self.db.get_download_path(&song.video_id) {
                song.local_path = Some(local);
            }
        }
        let gen = self.next_play_gen();
        if let Ok(mut p) = self.prefetched_next_id.lock() {
            *p = None;
        }
        if let Ok(mut active) = self.active_stream_url.lock() {
            *active = None;
        }
        if let Ok(mut sv) = self.scrobbled_vid.lock() {
            *sv = None;
        }
        let _ = self.db.record_play(&song);
        let liked = self.db.is_song_liked(&song.video_id);
        if let Ok(q) = self.queue.lock() {
            self.emit(UiEvent::TrackChanged {
                song: Some(song.clone()),
                queue: q.tracks().to_vec(),
                current_index: q.current_index(),
                liked,
            });
        }
        self.persist_queue();

        if !self.window_visible.load(Ordering::Relaxed) && self.notifications_enabled() {
            self.emit(UiEvent::DesktopNotify {
                title: song.title.clone(),
                body: song.artist.clone(),
            });
        }

        // ListenBrainz playing_now + Discord RPC
        let token = self
            .db
            .get_setting("listenbrainz_token")
            .unwrap_or_default();
        if !token.trim().is_empty() {
            let sg = song.clone();
            self.rt.spawn(async move {
                let _ = listenbrainz_submit(&token, &sg, true).await;
            });
        }
        if self.db.get_bool("discord_rpc", false) {
            let sg = song.clone();
            std::thread::spawn(move || update_discord_presence(Some(&sg), true));
        }
        // Sync to Listen Together room if joined
        if let Some(jam) = self.jam_handle.lock().ok().and_then(|g| g.clone()) {
            jam.send_control(
                "setTrack",
                serde_json::json!({
                    "track": {
                        "videoId": song.video_id,
                        "title": song.title,
                        "artist": song.artist,
                    }
                }),
            );
        }

        let b = self.clone();
        let art_song = song.clone();
        self.rt.spawn(async move {
            let art_path = if let Some(url) = art_song.high_res_thumbnail() {
                b.artwork.fetch_bytes_and_path(&url).await.map(|(_, p)| p)
            } else {
                None
            };
            b.mpris.send(MprisUpdate::Track {
                song: Some(art_song),
                art_path,
            });
        });

        self.start_song_with_exclusion(song, gen, None);
    }

    fn start_song_with_exclusion(
        self: &Arc<Self>,
        song: Song,
        gen: u64,
        excluded_url: Option<String>,
    ) {
        self.emit(UiEvent::StreamLoading(true));

        let b = self.clone();
        self.rt.spawn(async move {
            let title = format!("{} — {}", song.title, song.artist);
            if let Some(path) = &song.local_path {
                if b.current_play_gen() != gen {
                    return;
                }
                b.mpv.send(AudioCommand::PlayUrl {
                    url: path.to_string_lossy().into_owned(),
                    title,
                    user_agent: None,
                    referrer: None,
                    headers: Vec::new(),
                });
                b.emit(UiEvent::StreamLoading(false));
                return;
            }

            let resolved = match b
                .ytdlp
                .resolve_audio_stream_excluding(&song.video_id, excluded_url.as_deref())
                .await
            {
                Ok(s) => s,
                Err(e) => {
                    if b.current_play_gen() != gen {
                        return;
                    }
                    error!("Stream resolution failed for {}: {e}", song.video_id);
                    b.emit(UiEvent::StreamLoading(false));
                    let msg = match e {
                        StreamResolveError::YtDlpMissing => {
                            strings(b.current_lang()).ytdlp_missing_banner.to_string()
                        }
                        other => {
                            format!("{} {other}", strings(b.current_lang()).stream_error_prefix)
                        }
                    };
                    b.emit(UiEvent::StreamError(msg));
                    return;
                }
            };

            if b.current_play_gen() != gen {
                return;
            }

            if let Ok(mut active) = b.active_stream_url.lock() {
                *active = Some((gen, song.video_id.clone(), resolved.url.clone()));
            }

            if resolved.is_hls {
                b.mpv.send(AudioCommand::PlayUrl {
                    url: resolved.url,
                    title,
                    user_agent: resolved.user_agent,
                    referrer: resolved.referrer,
                    headers: resolved.headers,
                });
            } else {
                let local_url = b.proxy.register(&resolved);
                b.mpv.send(AudioCommand::PlayUrl {
                    url: local_url,
                    title,
                    user_agent: None,
                    referrer: None,
                    headers: Vec::new(),
                });
            }
            b.emit(UiEvent::StreamLoading(false));
        });
    }

    fn maybe_prefetch_next(self: &Arc<Self>) {
        let next_song = self.queue.lock().ok().and_then(|q| q.peek_next().cloned());
        let Some(song) = next_song else {
            return;
        };
        if song.local_path.is_some() {
            return;
        }
        {
            let Ok(mut p) = self.prefetched_next_id.lock() else {
                return;
            };
            if p.as_deref() == Some(song.video_id.as_str()) {
                return;
            }
            *p = Some(song.video_id.clone());
        }
        let b = self.clone();
        self.rt.spawn(async move {
            if let Ok(stream) = b.ytdlp.resolve_audio_stream(&song.video_id).await {
                if !stream.is_hls {
                    let local_url = b.proxy.register(&stream);
                    b.mpv.send(AudioCommand::AppendGapless { url: local_url });
                }
            }
        });
    }

    fn advance_track(self: &Arc<Self>, automatic: bool) {
        let next = {
            let Ok(mut q) = self.queue.lock() else {
                return;
            };
            let idx = q.next_index(automatic);
            idx.and_then(|i| q.jump_to(i).cloned())
        };
        if let Some(song) = next {
            self.start_song(song);
        }
    }

    pub fn load_library_snapshot(&self) -> LibrarySnapshot {
        let signed_in = self.repo.client().is_signed_in();
        LibrarySnapshot {
            signed_in,
            liked_songs: self.db.list_liked_songs(),
            yt_playlists: Vec::new(),
            yt_albums: Vec::new(),
            yt_artists: Vec::new(),
            yt_history: Vec::new(),
            local_playlists: self.db.list_local_playlists(),
            downloads: self.db.list_downloads(),
            local_tracks: self.db.list_local_tracks(),
            local_history: self.db.recent_plays(50),
        }
    }

    fn local_folders(&self) -> Vec<PathBuf> {
        let mut folders = Vec::new();
        if let Some(music) = dirs::audio_dir() {
            folders.push(music);
        }
        if let Some(raw) = self.db.get_setting("local_folders") {
            if let Ok(extra) = serde_json::from_str::<Vec<String>>(&raw) {
                for p in extra {
                    let pb = PathBuf::from(p);
                    if !folders.contains(&pb) {
                        folders.push(pb);
                    }
                }
            }
        }
        folders
    }

    pub fn handle(self: &Arc<Self>, cmd: UiCommand) {
        match cmd {
            UiCommand::LoadHome { params } => {
                let b = self.clone();
                self.emit(UiEvent::HomeLoading);
                self.rt.spawn(async move {
                    match b.repo.home(params.as_deref()).await {
                        Ok(feed) => {
                            if let Ok(mut g) = b.last_home_feed.lock() {
                                *g = Some(feed.clone());
                            }
                            b.emit(UiEvent::HomeLoaded {
                                feed,
                                active_params: params,
                            });
                        }
                        Err(e) => {
                            warn!("Home fetch failed: {e}");
                            b.emit(UiEvent::HomeFailed(e.to_string()));
                        }
                    }
                });
            }
            UiCommand::LoadHomeMore(token) => {
                let b = self.clone();
                self.rt.spawn(async move {
                    if let Ok(more) = b.repo.home_continuation(&token).await {
                        let merged = {
                            let mut g = b.last_home_feed.lock().expect("home lock");
                            let mut base = g.clone().unwrap_or_default();
                            base.shelves.extend(more.shelves);
                            base.continuation = more.continuation;
                            *g = Some(base.clone());
                            base
                        };
                        b.emit(UiEvent::HomeLoaded {
                            feed: merged,
                            active_params: None,
                        });
                    }
                });
            }
            UiCommand::LoadExplore => {
                let b = self.clone();
                self.rt.spawn(async move {
                    let (feed, moods) = tokio::join!(b.repo.explore(), b.repo.moods_and_genres(),);
                    b.emit(UiEvent::ExploreLoaded {
                        feed: feed.unwrap_or_default(),
                        moods: moods.unwrap_or_default(),
                    });
                });
            }
            UiCommand::OpenMoodBrowse { browse_id, params } => {
                let b = self.clone();
                self.emit(UiEvent::HomeLoading);
                self.rt.spawn(async move {
                    match b.repo.mood_browse(&browse_id, params.as_deref()).await {
                        Ok(feed) => b.emit(UiEvent::HomeLoaded {
                            feed,
                            active_params: params,
                        }),
                        Err(e) => b.emit(UiEvent::HomeFailed(e.to_string())),
                    }
                });
            }
            UiCommand::LoadLibrary => {
                let mut snap = self.load_library_snapshot();
                self.emit(UiEvent::LibraryLoaded(snap.clone()));
                if snap.signed_in {
                    let b = self.clone();
                    self.rt.spawn(async move {
                        let (liked, pls, albs, arts, hist) = tokio::join!(
                            b.repo.library_liked_songs(),
                            b.repo.library_playlists(),
                            b.repo.library_albums(),
                            b.repo.library_artists(),
                            b.repo.library_history(),
                        );
                        if let Ok(yt_liked) = liked {
                            for sg in yt_liked {
                                if !snap.liked_songs.iter().any(|x| x.video_id == sg.video_id) {
                                    snap.liked_songs.push(sg);
                                }
                            }
                        }
                        if let Ok(v) = pls {
                            snap.yt_playlists = v;
                        }
                        if let Ok(v) = albs {
                            snap.yt_albums = v;
                        }
                        if let Ok(v) = arts {
                            snap.yt_artists = v;
                        }
                        if let Ok(v) = hist {
                            snap.yt_history = v;
                        }
                        b.emit(UiEvent::LibraryLoaded(snap));
                    });
                }
            }
            UiCommand::LoadReplay => {
                let stats = self.db.replay_stats();
                self.emit(UiEvent::ReplayLoaded(stats));
            }
            UiCommand::Search { query, filter } => {
                let q = query.trim().to_string();
                if q.is_empty() {
                    return;
                }
                let _ = self.db.push_search_history(&q);
                let recent = self.db.recent_searches(12);
                let b = self.clone();
                self.emit(UiEvent::SearchLoading);
                self.rt.spawn(async move {
                    match b.repo.search(&q, filter).await {
                        Ok(hits) => b.emit(UiEvent::SearchLoaded {
                            query: q,
                            filter,
                            hits,
                            recent,
                        }),
                        Err(e) => b.emit(UiEvent::SearchFailed(e.to_string())),
                    }
                });
            }
            UiCommand::ClearSearchHistory => {
                let _ = self.db.clear_search_history();
                self.emit(UiEvent::RecentSearchesUpdated(Vec::new()));
            }
            UiCommand::FetchSuggestions(input) => {
                if input.trim().is_empty() {
                    return;
                }
                let b = self.clone();
                self.rt.spawn(async move {
                    if let Ok(s) = b.repo.search_suggestions(&input).await {
                        b.emit(UiEvent::SuggestionsLoaded(s));
                    }
                });
            }
            UiCommand::OpenAlbumOrPlaylist(browse_id) => {
                let b = self.clone();
                self.emit(UiEvent::DetailLoading);
                self.rt.spawn(async move {
                    match b.repo.album_or_playlist(&browse_id).await {
                        Ok(page) => {
                            if let Ok(mut g) = b.last_detail_page.lock() {
                                *g = Some(page.clone());
                            }
                            b.emit(UiEvent::AlbumOrPlaylistLoaded(page));
                        }
                        Err(e) => b.emit(UiEvent::DetailFailed(e.to_string())),
                    }
                });
            }
            UiCommand::OpenLocalPlaylist(playlist_id) => {
                let pls = self.db.list_local_playlists();
                if let Some(meta) = pls.into_iter().find(|p| p.id == playlist_id) {
                    let tracks = self.db.get_local_playlist_tracks(&playlist_id);
                    let page = AlbumOrPlaylistPage {
                        browse_id: playlist_id,
                        title: meta.title,
                        subtitle: format!("{} tracks", tracks.len()),
                        description: (!meta.description.is_empty()).then_some(meta.description),
                        thumbnail_url: tracks.first().and_then(|s| s.thumbnail_url.clone()),
                        tracks,
                        continuation: None,
                    };
                    self.emit(UiEvent::AlbumOrPlaylistLoaded(page));
                }
            }
            UiCommand::LoadDetailMore(token) => {
                let b = self.clone();
                self.rt.spawn(async move {
                    if let Ok(more) = b.repo.album_or_playlist_continuation(&token).await {
                        let updated = {
                            let mut g = b.last_detail_page.lock().expect("detail lock");
                            g.as_mut().map(|base| {
                                base.tracks.extend(more.tracks);
                                base.continuation = more.continuation;
                                base.clone()
                            })
                        };
                        if let Some(page) = updated {
                            b.emit(UiEvent::AlbumOrPlaylistAppended(page));
                        }
                    }
                });
            }
            UiCommand::OpenArtist(browse_id) => {
                let b = self.clone();
                self.emit(UiEvent::DetailLoading);
                self.rt.spawn(async move {
                    match b.repo.artist(&browse_id).await {
                        Ok(page) => b.emit(UiEvent::ArtistLoaded(page)),
                        Err(e) => b.emit(UiEvent::DetailFailed(e.to_string())),
                    }
                });
            }
            UiCommand::PlayTracks { songs, start_index } => {
                let chosen = self
                    .queue
                    .lock()
                    .ok()
                    .and_then(|mut q| q.play_tracks(songs, start_index).cloned());
                if let Some(song) = chosen {
                    self.start_song(song);
                }
            }
            UiCommand::PlaySongWithRadio(song) => {
                let chosen = self
                    .queue
                    .lock()
                    .ok()
                    .and_then(|mut q| q.play_tracks(vec![song.clone()], 0).cloned());
                if let Some(seed) = chosen {
                    self.start_song(seed.clone());
                    let b = self.clone();
                    let gen = self.current_play_gen();
                    self.rt.spawn(async move {
                        if let Ok(radio) = b.repo.radio_tracks(&seed.video_id, 25).await {
                            if b.current_play_gen() != gen {
                                return;
                            }
                            let changed = b
                                .queue
                                .lock()
                                .ok()
                                .map(|mut q| q.replace_tail_with_radio(&seed.video_id, radio))
                                .unwrap_or(false);
                            if changed {
                                b.emit_queue();
                            }
                        }
                    });
                }
            }
            UiCommand::PlayLocalFile(path) => {
                let song = read_local_song(&path, &self.paths.artwork_cache_dir);
                self.handle(UiCommand::PlayTracks {
                    songs: vec![song],
                    start_index: 0,
                });
            }
            UiCommand::PlayVideoId(vid) => {
                let song = Song {
                    video_id: vid.clone(),
                    title: format!("YouTube ({vid})"),
                    artist: "YouTube Music".into(),
                    artist_id: None,
                    album_id: None,
                    album_name: None,
                    thumbnail_url: Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")),
                    duration_text: None,
                    duration_secs: None,
                    is_explicit: false,
                    is_video: false,
                    local_path: None,
                };
                self.handle(UiCommand::PlaySongWithRadio(song));
            }
            UiCommand::PlayNext(song) => {
                let was_empty = self
                    .queue
                    .lock()
                    .map(|q| q.current_track().is_none())
                    .unwrap_or(false);
                if let Ok(mut q) = self.queue.lock() {
                    q.play_next(song.clone());
                }
                if was_empty {
                    self.start_song(song);
                } else {
                    self.emit_queue();
                    self.emit(UiEvent::Toast(
                        strings(self.current_lang()).added_play_next.to_string(),
                    ));
                }
            }
            UiCommand::AddToQueue(song) => {
                let was_empty = self
                    .queue
                    .lock()
                    .map(|q| q.current_track().is_none())
                    .unwrap_or(false);
                if let Ok(mut q) = self.queue.lock() {
                    q.add_to_queue(song.clone());
                }
                if was_empty {
                    self.start_song(song);
                } else {
                    self.emit_queue();
                    self.emit(UiEvent::Toast(
                        strings(self.current_lang()).added_queue.to_string(),
                    ));
                }
            }
            UiCommand::ToggleLike(song) => {
                let next_liked = !self.db.is_song_liked(&song.video_id);
                let _ = self.db.set_song_liked(&song, next_liked);
                self.emit(UiEvent::LikeStatusChanged {
                    video_id: song.video_id.clone(),
                    liked: next_liked,
                });
                if self.repo.client().is_signed_in() && song.has_yt_id() {
                    let b = self.clone();
                    let vid = song.video_id.clone();
                    self.rt.spawn(async move {
                        let _ = b.repo.like_song(&vid, next_liked).await;
                    });
                }
            }
            UiCommand::DownloadSong(song) => {
                if song.local_path.is_some() || self.db.get_download_path(&song.video_id).is_some()
                {
                    self.emit(UiEvent::Toast(
                        strings(self.current_lang()).downloaded.into(),
                    ));
                    return;
                }
                let b = self.clone();
                self.rt.spawn(async move {
                    match b.ytdlp.resolve_audio_stream(&song.video_id).await {
                        Ok(stream) => {
                            match download_stream_to_dir(&song, &stream, &b.paths.music_dir).await {
                                Ok((path, size)) => {
                                    let _ = b.db.record_download(&song, &path, size);
                                    b.emit(UiEvent::Toast(format!(
                                        "{}: {}",
                                        strings(b.current_lang()).downloaded,
                                        song.title
                                    )));
                                }
                                Err(e) => b.emit(UiEvent::Toast(format!("Download failed: {e}"))),
                            }
                        }
                        Err(e) => b.emit(UiEvent::Toast(format!("Download failed: {e}"))),
                    }
                });
            }
            UiCommand::SavePlaylistToAccount(pid) => {
                if self.repo.client().is_signed_in() {
                    let b = self.clone();
                    self.rt.spawn(async move {
                        let _ = b.repo.save_playlist(&pid, true).await;
                    });
                }
                self.emit(UiEvent::Toast(strings(self.current_lang()).saved.into()));
            }
            UiCommand::SubscribeArtist(cid) => {
                if self.repo.client().is_signed_in() {
                    let b = self.clone();
                    self.rt.spawn(async move {
                        let _ = b.repo.subscribe_artist(&cid, true).await;
                    });
                }
                self.emit(UiEvent::Toast(strings(self.current_lang()).saved.into()));
            }
            UiCommand::CreatePlaylist(title) => {
                let _ = self.db.create_local_playlist(&title, "");
                if self.repo.client().is_signed_in() {
                    let b = self.clone();
                    let t = title.clone();
                    self.rt.spawn(async move {
                        let _ = b.repo.create_playlist(&t, "", &[]).await;
                    });
                }
                self.handle(UiCommand::LoadLibrary);
            }
            UiCommand::SaveMixAsPlaylist { title, songs } => {
                if let Ok(pl) = self.db.create_local_playlist(&title, "AI DJ Mix") {
                    for sg in &songs {
                        let _ = self.db.add_song_to_local_playlist(&pl.id, sg);
                    }
                }
                if self.repo.client().is_signed_in() {
                    let b = self.clone();
                    let vids: Vec<String> = songs
                        .iter()
                        .filter(|s| s.has_yt_id())
                        .map(|s| s.video_id.clone())
                        .collect();
                    let t = title.clone();
                    self.rt.spawn(async move {
                        let _ = b.repo.create_playlist(&t, "Notava AI DJ", &vids).await;
                    });
                }
                self.emit(UiEvent::Toast(strings(self.current_lang()).saved.into()));
            }
            UiCommand::ScanLocalMusic => {
                let b = self.clone();
                let folders = b.local_folders();
                let art_dir = b.paths.artwork_cache_dir.clone();
                self.rt.spawn(async move {
                    let tracks =
                        tokio::task::spawn_blocking(move || scan_music_folders(&folders, &art_dir))
                            .await
                            .unwrap_or_default();
                    let count = tracks.len();
                    let _ = b.db.replace_local_tracks(&tracks);
                    b.emit(UiEvent::Toast(format!("Scanned {count} local tracks")));
                    b.handle(UiCommand::LoadLibrary);
                });
            }
            UiCommand::AddLocalFolder(folder) => {
                let mut extra: Vec<String> = self
                    .db
                    .get_setting("local_folders")
                    .and_then(|r| serde_json::from_str(&r).ok())
                    .unwrap_or_default();
                let s = folder.to_string_lossy().into_owned();
                if !extra.contains(&s) {
                    extra.push(s);
                    if let Ok(json) = serde_json::to_string(&extra) {
                        let _ = self.db.set_setting("local_folders", &json);
                    }
                }
                self.handle(UiCommand::ScanLocalMusic);
            }
            UiCommand::JumpToQueueIndex(idx) => {
                let song = self
                    .queue
                    .lock()
                    .ok()
                    .and_then(|mut q| q.jump_to(idx).cloned());
                if let Some(s) = song {
                    self.start_song(s);
                }
            }
            UiCommand::MoveQueueItem { from, to } => {
                if let Ok(mut q) = self.queue.lock() {
                    q.move_item(from, to);
                }
                self.emit_queue();
            }
            UiCommand::RemoveQueueItem(idx) => {
                // Fix High #9: removing current or last track stops libmpv or advances to new current
                let (removed_current, new_current, tracks_copy, cur_idx) = {
                    let Ok(mut q) = self.queue.lock() else {
                        return;
                    };
                    let was_cur = q.current_index() == Some(idx);
                    q.remove(idx);
                    (
                        was_cur,
                        q.current_track().cloned(),
                        q.tracks().to_vec(),
                        q.current_index(),
                    )
                };
                if removed_current {
                    if let Some(next_song) = new_current {
                        self.start_song(next_song);
                    } else {
                        self.mpv.send(AudioCommand::Stop);
                        self.mpris.send(MprisUpdate::Track {
                            song: None,
                            art_path: None,
                        });
                        self.emit(UiEvent::TrackChanged {
                            song: None,
                            queue: tracks_copy,
                            current_index: cur_idx,
                            liked: false,
                        });
                        self.persist_queue();
                    }
                } else {
                    self.emit_queue();
                }
            }
            UiCommand::TogglePause => self.mpv.send(AudioCommand::TogglePause),
            UiCommand::Pause => self.mpv.send(AudioCommand::Pause),
            UiCommand::Resume => self.mpv.send(AudioCommand::Resume),
            UiCommand::StopPlayback => self.mpv.send(AudioCommand::Stop),
            UiCommand::Next => self.advance_track(false),
            UiCommand::Previous => {
                let snap = self.mpv.snapshot();
                if snap.position_secs > 4.0 {
                    self.mpv.send(AudioCommand::SeekAbsolute(0.0));
                    self.mpris.send(MprisUpdate::Seeked(0.0));
                } else {
                    let prev = self.queue.lock().ok().and_then(|mut q| {
                        let idx = q.prev_index()?;
                        q.jump_to(idx).cloned()
                    });
                    if let Some(song) = prev {
                        self.start_song(song);
                    }
                }
            }
            UiCommand::SeekAbsolute(secs) => {
                self.mpv.send(AudioCommand::SeekAbsolute(secs));
                self.mpris.send(MprisUpdate::Seeked(secs));
            }
            UiCommand::SeekRelative(delta) => {
                let next_pos = (self.mpv.snapshot().position_secs + delta).max(0.0);
                self.mpv.send(AudioCommand::SeekRelative(delta));
                self.mpris.send(MprisUpdate::Seeked(next_pos));
            }
            UiCommand::SetVolume(vol) => {
                let clamped = vol.clamp(0.0, 100.0);
                let _ = self.db.set_f64("volume", clamped);
                self.mpv.send(AudioCommand::SetVolume(clamped));
            }
            UiCommand::SetShuffle(s) => {
                if let Ok(mut q) = self.queue.lock() {
                    q.set_shuffle(s);
                }
                self.emit_queue();
            }
            UiCommand::ToggleShuffle => {
                if let Ok(mut q) = self.queue.lock() {
                    let next = !q.shuffle();
                    q.set_shuffle(next);
                }
                self.emit_queue();
            }
            UiCommand::SetRepeat(r) => {
                if let Ok(mut q) = self.queue.lock() {
                    q.set_repeat(r);
                }
                self.emit_queue();
            }
            UiCommand::CycleRepeat => {
                if let Ok(mut q) = self.queue.lock() {
                    let next = q.repeat().cycle();
                    q.set_repeat(next);
                }
                self.emit_queue();
            }
            UiCommand::SetEqualizer {
                enabled,
                bands_db,
                balance,
                loudness_norm,
            } => {
                let _ = self.db.set_bool("eq_enabled", enabled);
                let _ = self.db.set_f64("eq_balance", balance);
                let _ = self.db.set_bool("loudness_norm", loudness_norm);
                if let Ok(json) = serde_json::to_string(&bands_db) {
                    let _ = self.db.set_setting("eq_bands", &json);
                }
                self.mpv.send(AudioCommand::SetEqualizer {
                    enabled,
                    bands_db,
                    balance,
                    loudness_norm,
                });
            }
            UiCommand::SetSpeed(spd) => self.mpv.send(AudioCommand::SetSpeed(spd)),
            UiCommand::SetSleepTimer(mins) => {
                if mins == 0 {
                    if let Ok(mut g) = self.sleep_end_at.lock() {
                        *g = None;
                    }
                    self.sleep_end_track.store(false, Ordering::SeqCst);
                } else if mins < 0 {
                    if let Ok(mut g) = self.sleep_end_at.lock() {
                        *g = None;
                    }
                    self.sleep_end_track.store(true, Ordering::SeqCst);
                } else {
                    if let Ok(mut g) = self.sleep_end_at.lock() {
                        *g = Some(
                            std::time::Instant::now()
                                + std::time::Duration::from_secs((mins as u64) * 60),
                        );
                    }
                    self.sleep_end_track.store(false, Ordering::SeqCst);
                }
            }
            UiCommand::LoadRelated(song) => {
                if let Some(cached) = self.repo.cached_related_tracks(&song) {
                    self.emit(UiEvent::RelatedLoaded {
                        video_id: song.video_id,
                        songs: cached,
                    });
                    return;
                }
                let vid = song.video_id.clone();
                self.emit(UiEvent::RelatedLoading(vid.clone()));
                let b = self.clone();
                self.rt.spawn(async move {
                    match b.repo.related_tracks(&song).await {
                        Ok(songs) => b.emit(UiEvent::RelatedLoaded {
                            video_id: vid,
                            songs,
                        }),
                        Err(e) => b.emit(UiEvent::RelatedFailed {
                            video_id: vid,
                            error: e.to_string(),
                        }),
                    }
                });
            }
            UiCommand::LoadLyrics(song) => {
                if let Some(cached) = self.lyrics.cached(&song.video_id) {
                    self.emit(UiEvent::LyricsLoaded {
                        video_id: song.video_id.clone(),
                        lyrics: Some(cached),
                    });
                    let b = self.clone();
                    self.rt.spawn(async move {
                        let anns = fetch_genius_annotations(&song.title, &song.artist).await;
                        if !anns.is_empty() {
                            b.emit(UiEvent::GeniusLoaded {
                                video_id: song.video_id,
                                annotations: anns,
                            });
                        }
                    });
                    return;
                }
                let vid = song.video_id.clone();
                self.emit(UiEvent::LyricsLoading(vid.clone()));
                let b = self.clone();
                self.rt.spawn(async move {
                    let lyrics = b.lyrics.fetch(&song).await;
                    b.emit(UiEvent::LyricsLoaded {
                        video_id: vid.clone(),
                        lyrics,
                    });
                    let anns = fetch_genius_annotations(&song.title, &song.artist).await;
                    if !anns.is_empty() {
                        b.emit(UiEvent::GeniusLoaded {
                            video_id: vid,
                            annotations: anns,
                        });
                    }
                });
            }
            UiCommand::RequestSongAiReport {
                song,
                lyrics_snippet,
            } => {
                let b = self.clone();
                let cfg = self.ai_config();
                let lang = self.current_lang();
                self.rt.spawn(async move {
                    let report =
                        AiEngine::song_report(&song, lyrics_snippet.as_deref(), &cfg, lang).await;
                    b.emit(UiEvent::SongAiReportLoaded(report));
                });
            }
            UiCommand::RequestArtistAiReport(page) => {
                let b = self.clone();
                let cfg = self.ai_config();
                let lang = self.current_lang();
                self.rt.spawn(async move {
                    let report = AiEngine::artist_report(&page, &cfg, lang).await;
                    b.emit(UiEvent::ArtistAiReportLoaded(report));
                });
            }
            UiCommand::ExplainLyricLine { song, line } => {
                let b = self.clone();
                let cfg = self.ai_config();
                let lang = self.current_lang();
                self.rt.spawn(async move {
                    let text = AiEngine::explain_lyric_line(&song, &line, &cfg, lang).await;
                    b.emit(UiEvent::Toast(text));
                });
            }
            UiCommand::RunAiDj { prompt, seed } => {
                let b = self.clone();
                let cfg = self.ai_config();
                let lang = self.current_lang();
                let taste: Vec<String> = self
                    .db
                    .replay_stats()
                    .top_artists
                    .into_iter()
                    .take(5)
                    .map(|(n, _, _)| n)
                    .collect();
                self.emit(UiEvent::AiDjLoading);
                self.rt.spawn(async move {
                    let plan =
                        AiEngine::curate_ai_dj(&prompt, seed.as_ref(), &taste, &cfg, lang).await;
                    let mut resolved = Vec::new();
                    if !plan.tracks.is_empty() {
                        for idea in plan.tracks.iter().take(12) {
                            let q = format!("{} {}", idea.artist, idea.title);
                            if let Ok(hits) = b.repo.search(&q, SearchFilter::Songs).await {
                                if let Some(SearchHit::Track(sg)) = hits.into_iter().next() {
                                    resolved.push(sg);
                                }
                            }
                        }
                    } else if let Ok(hits) = b.repo.search(&prompt, SearchFilter::Songs).await {
                        for h in hits.into_iter().take(15) {
                            if let SearchHit::Track(sg) = h {
                                resolved.push(sg);
                            }
                        }
                    }
                    b.emit(UiEvent::AiDjLoaded {
                        plan,
                        songs: resolved,
                    });
                });
            }
            UiCommand::OpenAiDjWithSeed(song) => self.emit(UiEvent::OpenAiDjWithSeed(song)),
            UiCommand::OpenEqualizer => self.emit(UiEvent::OpenEqualizer),
            UiCommand::SaveAiConfig(cfg) => {
                let _ = self.db.set_setting("ai_provider", cfg.provider.as_str());
                let _ = self.db.set_setting("ai_base_url", &cfg.base_url);
                let _ = self.db.set_setting("ai_model", &cfg.model);
                let _ = self.db.set_setting("ai_api_key", &cfg.api_key);
                if let Ok(mut g) = self.ai_config.lock() {
                    *g = cfg;
                }
            }
            UiCommand::DetectOllama => {
                let b = self.clone();
                let url = self.ai_config().base_url;
                self.rt.spawn(async move {
                    match detect_ollama_models(&url).await {
                        Ok(models) => {
                            let msg = if models.is_empty() {
                                "Ollama running (no models found)".into()
                            } else {
                                format!("Ollama detected: {}", models.join(", "))
                            };
                            b.emit(UiEvent::AiStatus(msg.clone()));
                            b.emit(UiEvent::Toast(msg));
                        }
                        Err(e) => {
                            let msg = format!("Ollama not found: {e}");
                            b.emit(UiEvent::AiStatus(msg.clone()));
                            b.emit(UiEvent::Toast(msg));
                        }
                    }
                });
            }
            UiCommand::TestAiConnection => {
                let b = self.clone();
                let cfg = self.ai_config();
                self.rt.spawn(async move {
                    let msg = match test_connection(&cfg).await {
                        Ok(s) => s,
                        Err(e) => format!("Failed: {e}"),
                    };
                    b.emit(UiEvent::AiStatus(msg.clone()));
                    b.emit(UiEvent::Toast(msg));
                });
            }
            UiCommand::AccountStartBrowserLogin => {
                let b = self.clone();
                let my_gen = self.login_poll_gen.fetch_add(1, Ordering::SeqCst) + 1;
                let detected = ordered_browsers_for_signin();
                let browsers = if detected.is_empty() {
                    BrowserKind::ALL.to_vec()
                } else {
                    detected
                };
                let browser_name = detect_default_browser()
                    .or_else(|| browsers.first().copied())
                    .map(|k| k.display_name().to_string());
                let mut baselines: std::collections::HashMap<
                    BrowserKind,
                    Option<std::time::SystemTime>,
                > = browsers
                    .iter()
                    .map(|&k| (k, latest_cookie_db_mtime(k)))
                    .collect();
                self.emit(UiEvent::AccountBrowserLoginWaiting {
                    active: true,
                    open_url: true,
                    browser_name,
                });
                self.rt.spawn(async move {
                    // Up to 120 * 1.5s = 3 minutes of lightweight mtime polling
                    for _ in 0..120 {
                        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                        if b.login_poll_gen.load(Ordering::SeqCst) != my_gen {
                            return;
                        }
                        for &kind in &browsers {
                            let cur = latest_cookie_db_mtime(kind);
                            let prev = baselines.get(&kind).copied().flatten();
                            let changed = match (cur, prev) {
                                (Some(c), Some(p)) => c > p,
                                (Some(_), None) => true,
                                _ => false,
                            };
                            if changed {
                                baselines.insert(kind, cur);
                                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                                if b.login_poll_gen.load(Ordering::SeqCst) != my_gen {
                                    return;
                                }
                                if let Ok(cookie) = import_cookies_from_browser(kind).await {
                                    b.finish_sign_in(cookie).await;
                                    return;
                                }
                            }
                        }
                    }
                    if b.login_poll_gen.load(Ordering::SeqCst) == my_gen {
                        b.emit(UiEvent::AccountBrowserLoginWaiting {
                            active: false,
                            open_url: false,
                            browser_name: None,
                        });
                        b.emit(UiEvent::Toast(
                            strings(b.current_lang()).signin_timeout_toast.into(),
                        ));
                    }
                });
            }
            UiCommand::AccountCompleteBrowserLogin => {
                let b = self.clone();
                self.rt.spawn(async move {
                    match import_cookies_from_any_browser().await {
                        Ok((_, cookie)) => b.finish_sign_in(cookie).await,
                        Err(_) => b.emit(UiEvent::Toast(
                            strings(b.current_lang()).signin_not_found_toast.into(),
                        )),
                    }
                });
            }
            UiCommand::AccountCancelBrowserLogin => {
                self.login_poll_gen.fetch_add(1, Ordering::SeqCst);
                self.emit(UiEvent::AccountBrowserLoginWaiting {
                    active: false,
                    open_url: false,
                    browser_name: None,
                });
            }
            UiCommand::AccountImportBrowser(kind) => {
                let b = self.clone();
                self.rt.spawn(async move {
                    match import_cookies_from_browser(kind).await {
                        Ok(cookie) => b.finish_sign_in(cookie).await,
                        Err(e) => b.emit(UiEvent::Toast(format!("Import failed: {e}"))),
                    }
                });
            }
            UiCommand::AccountPasteCookie(raw) => {
                if let Some(cookie) = extract_cookie_from_paste(&raw) {
                    let b = self.clone();
                    self.rt.spawn(async move {
                        b.finish_sign_in(cookie).await;
                    });
                } else {
                    self.emit(UiEvent::Toast(
                        "Invalid cookie/cURL snippet (missing SAPISID)".into(),
                    ));
                }
            }
            UiCommand::AccountSignOut => {
                self.login_poll_gen.fetch_add(1, Ordering::SeqCst);
                clear_cookie_secure(&self.paths.cookie_path);
                self.repo.client().set_cookie(None);
                self.ytdlp.set_cookie_header(None);
                if let Ok(mut g) = self.account_profile.lock() {
                    *g = None;
                }
                self.emit(UiEvent::AccountBrowserLoginWaiting {
                    active: false,
                    open_url: false,
                    browser_name: None,
                });
                self.emit(UiEvent::AccountChanged {
                    profile: None,
                    signed_in: false,
                });
                self.emit(UiEvent::Toast(
                    strings(self.current_lang()).signout_toast.into(),
                ));
            }
            UiCommand::ExportBackup(path) => match self.db.export_backup_json() {
                Ok(json) => match std::fs::write(&path, json) {
                    Ok(()) => self.emit(UiEvent::Toast(format!(
                        "Backup saved to {}",
                        path.display()
                    ))),
                    Err(e) => self.emit(UiEvent::Toast(format!("Export failed: {e}"))),
                },
                Err(e) => self.emit(UiEvent::Toast(format!("Export failed: {e}"))),
            },
            UiCommand::ImportBackup(path) => match std::fs::read_to_string(&path) {
                Ok(raw) => match self.db.import_backup_json(&raw) {
                    Ok(n) => {
                        self.emit(UiEvent::Toast(format!("Imported {n} items from backup")));
                        self.handle(UiCommand::LoadLibrary);
                    }
                    Err(e) => self.emit(UiEvent::Toast(format!("Import failed: {e}"))),
                },
                Err(e) => self.emit(UiEvent::Toast(format!("Read failed: {e}"))),
            },
            UiCommand::JamCreate {
                server,
                display_name,
            } => {
                let b = self.clone();
                let (ev_tx, mut ev_rx) = tokio::sync::mpsc::channel::<JamEvent>(32);
                self.rt.spawn(async move {
                    match create_party(&server, &display_name, ev_tx).await {
                        Ok(handle) => {
                            let link = format_invite_link(&handle.code, &handle.server);
                            let code = handle.code.clone();
                            if let Ok(mut g) = b.jam_handle.lock() {
                                *g = Some(handle);
                            }
                            b.emit(UiEvent::JamConnected {
                                code,
                                invite_link: link,
                                is_host: true,
                            });
                            while let Some(ev) = ev_rx.recv().await {
                                b.handle_jam_event(ev);
                            }
                        }
                        Err(e) => b.emit(UiEvent::Toast(format!("Listen Together error: {e}"))),
                    }
                });
            }
            UiCommand::JamJoin {
                server,
                code_or_link,
                display_name,
            } => {
                let Some((code, opt_srv)) = parse_invite_input(&code_or_link) else {
                    self.emit(UiEvent::Toast("Invalid room code or invite link".into()));
                    return;
                };
                let target_srv = opt_srv.unwrap_or(server);
                let b = self.clone();
                let (ev_tx, mut ev_rx) = tokio::sync::mpsc::channel::<JamEvent>(32);
                self.rt.spawn(async move {
                    match join_party(&target_srv, &code, &display_name, ev_tx).await {
                        Ok(handle) => {
                            let link = format_invite_link(&handle.code, &handle.server);
                            if let Ok(mut g) = b.jam_handle.lock() {
                                *g = Some(handle);
                            }
                            b.emit(UiEvent::JamConnected {
                                code,
                                invite_link: link,
                                is_host: false,
                            });
                            while let Some(ev) = ev_rx.recv().await {
                                b.handle_jam_event(ev);
                            }
                        }
                        Err(e) => b.emit(UiEvent::Toast(format!("Join failed: {e}"))),
                    }
                });
            }
            UiCommand::JamLeave => {
                if let Ok(mut g) = self.jam_handle.lock() {
                    if let Some(h) = g.take() {
                        h.leave();
                    }
                }
                self.emit(UiEvent::JamDisconnected);
            }
            UiCommand::SetThemeMode(mode) => {
                let _ = self.db.set_setting("theme_mode", mode.as_str());
                self.emit(UiEvent::ThemeModeChanged(mode));
            }
            UiCommand::SetReduceAnimations(enabled) => {
                let _ = self.db.set_bool("reduce_animations", enabled);
                self.emit(UiEvent::ReduceAnimationsChanged(enabled));
            }
            UiCommand::SetNotificationsEnabled(enabled) => {
                let _ = self.db.set_bool("notifications_enabled", enabled);
            }
            UiCommand::SetDiscordRpc(enabled) => {
                let _ = self.db.set_bool("discord_rpc", enabled);
                if !enabled {
                    std::thread::spawn(|| update_discord_presence(None, false));
                }
            }
            UiCommand::SetListenBrainzToken(tok) => {
                let _ = self.db.set_setting("listenbrainz_token", tok.trim());
            }
            UiCommand::CheckYtDlp => {
                let b = self.clone();
                self.rt.spawn(async move {
                    let status = match YtDlpResolver::check_available().await {
                        Ok(ver) => match YtDlpResolver::detect_js_runtime().await {
                            Some(js) => Ok(format!("{ver} · {js}")),
                            None => Ok(ver),
                        },
                        Err(e) => Err(e.to_string()),
                    };
                    b.emit(UiEvent::YtDlpStatus(status));
                });
            }
            UiCommand::CheckForUpdates { manual } => {
                if manual {
                    self.emit(UiEvent::UpdateChecking);
                }
                let b = self.clone();
                self.rt.spawn(async move {
                    match check_for_update().await {
                        Ok(Some(info)) => b.emit(UiEvent::UpdateAvailable(info)),
                        Ok(None) => b.emit(UiEvent::UpdateUpToDate { manual }),
                        Err(e) => {
                            warn!("Update check failed: {e}");
                            if manual {
                                b.emit(UiEvent::UpdateFailed {
                                    message: e.to_string(),
                                    fallback_cmd: None,
                                    release_url: "https://github.com/halildnm/Notava/releases"
                                        .to_string(),
                                });
                            }
                        }
                    }
                });
            }
            UiCommand::InstallUpdate(info) => {
                let b = self.clone();
                let st = strings(b.current_lang());
                b.emit(UiEvent::UpdateProgress(st.update_downloading.to_string()));
                self.rt.spawn(async move {
                    let pkg_path = match download_and_verify_update(&info, &b.cache_dir).await {
                        Ok(p) => p,
                        Err(e) => {
                            b.emit(UiEvent::UpdateFailed {
                                message: e.to_string(),
                                fallback_cmd: None,
                                release_url: info.release_url,
                            });
                            return;
                        }
                    };
                    let st = strings(b.current_lang());
                    b.emit(UiEvent::UpdateProgress(st.update_installing.to_string()));
                    match install_update_package(info.package_kind, &pkg_path).await {
                        Ok(()) => b.emit(UiEvent::UpdateInstalled(info.version)),
                        Err(e) => {
                            let cmd = manual_upgrade_command(info.package_kind, &pkg_path);
                            b.emit(UiEvent::UpdateFailed {
                                message: e.to_string(),
                                fallback_cmd: Some(cmd),
                                release_url: info.release_url,
                            });
                        }
                    }
                });
            }
            UiCommand::RestartApp => {
                // Fix Critical #2: spawn detached wait-until-exit helper before quitting
                let bin = if std::path::Path::new("/usr/bin/notava").is_file() {
                    PathBuf::from("/usr/bin/notava")
                } else {
                    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("notava"))
                };
                if let Err(e) = spawn_restart_helper(std::process::id(), &bin) {
                    warn!("Failed to spawn restart helper: {e}");
                }
                self.mpv.send(AudioCommand::Shutdown);
                self.mpris.send(MprisUpdate::Shutdown);
                self.emit(UiEvent::Quit);
            }
            UiCommand::SetLanguageSetting(setting) => {
                let _ = self.db.set_setting("language", &setting);
                let new_lang = Lang::from_setting(&setting);
                if let Ok(mut g) = self.lang.lock() {
                    *g = new_lang;
                }
                self.repo.client().set_lang(new_lang);
                self.tray.update_lang(&self.rt, new_lang);
                self.emit(UiEvent::LanguageChanged(new_lang));
                // Refresh Home feed in new language
                self.handle(UiCommand::LoadHome { params: None });
            }
            UiCommand::SetMinimizeToTray(enabled) => {
                let _ = self.db.set_bool("minimize_to_tray", enabled);
                self.emit(UiEvent::MinimizeToTrayChanged(enabled));
            }
            UiCommand::SetWindowVisible(vis) => {
                self.window_visible.store(vis, Ordering::Relaxed);
                self.refresh_tray(self.mpv.snapshot().playing);
            }
            UiCommand::ToggleMiniWindow => self.emit(UiEvent::ToggleMiniWindow),
            UiCommand::ToggleMainWindow => self.emit(UiEvent::ToggleMainWindow),
            UiCommand::ShowMainWindow => self.emit(UiEvent::ShowMainWindow),
            UiCommand::Quit => {
                self.persist_queue();
                self.mpv.send(AudioCommand::Shutdown);
                self.mpris.send(MprisUpdate::Shutdown);
                self.emit(UiEvent::Quit);
            }
        }
    }

    async fn finish_sign_in(self: &Arc<Self>, cookie: String) {
        self.login_poll_gen.fetch_add(1, Ordering::SeqCst);
        let _ = save_cookie_secure(&self.paths.cookie_path, &cookie);
        self.repo.client().set_cookie(Some(cookie.clone()));
        self.ytdlp.set_cookie_header(Some(cookie));
        let profile = self.repo.account_profile().await.ok().flatten();
        if let Ok(mut g) = self.account_profile.lock() {
            *g = profile.clone();
        }
        self.emit(UiEvent::AccountBrowserLoginWaiting {
            active: false,
            open_url: false,
            browser_name: None,
        });
        self.emit(UiEvent::AccountChanged {
            profile,
            signed_in: true,
        });
        self.emit(UiEvent::Toast(
            strings(self.current_lang()).signin_success_toast.into(),
        ));
        self.handle(UiCommand::LoadHome { params: None });
        self.handle(UiCommand::LoadLibrary);
    }

    fn handle_jam_event(self: &Arc<Self>, ev: JamEvent) {
        match ev {
            JamEvent::Members(m) => self.emit(UiEvent::JamMembers(m)),
            JamEvent::RemoteControl {
                video_id,
                position_secs,
                playing,
                ..
            } => {
                if let Some(vid) = video_id {
                    let same = self
                        .current_song()
                        .map(|s| s.video_id == vid)
                        .unwrap_or(false);
                    if !same && Song::is_valid_yt_id(&vid) {
                        self.handle(UiCommand::PlayVideoId(vid));
                    }
                }
                if let Some(pos) = position_secs {
                    let cur = self.mpv.snapshot().position_secs;
                    if (cur - pos).abs() > 2.5 {
                        self.mpv.send(AudioCommand::SeekAbsolute(pos));
                    }
                }
                if let Some(pl) = playing {
                    self.mpv.send(if pl {
                        AudioCommand::Resume
                    } else {
                        AudioCommand::Pause
                    });
                }
            }
            JamEvent::Disconnected(_) => {
                if let Ok(mut g) = self.jam_handle.lock() {
                    *g = None;
                }
                self.emit(UiEvent::JamDisconnected);
            }
            JamEvent::Error(e) => self.emit(UiEvent::Toast(format!("Jam: {e}"))),
            JamEvent::Connected { .. } => {}
        }
    }
}

fn load_ai_config(db: &AppDb) -> AiConfig {
    let provider = db
        .get_setting("ai_provider")
        .map(|s| AiProviderKind::from_setting(&s))
        .unwrap_or(AiProviderKind::FreeKeyless);
    AiConfig {
        provider,
        base_url: db
            .get_setting("ai_base_url")
            .unwrap_or_else(|| "http://127.0.0.1:11434".into()),
        model: db
            .get_setting("ai_model")
            .unwrap_or_else(|| "llama3.2".into()),
        api_key: db.get_setting("ai_api_key").unwrap_or_default(),
    }
}

fn load_eq_bands(db: &AppDb) -> [f64; 7] {
    db.get_setting("eq_bands")
        .and_then(|s| serde_json::from_str::<[f64; 7]>(&s).ok())
        .unwrap_or([0.0; 7])
}
