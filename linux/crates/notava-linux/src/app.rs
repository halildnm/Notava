use crate::platform::mpris::{MprisHandle, MprisUpdate};
use crate::platform::tray::TrayHandle;
use crate::ui::artwork::ArtworkLoader;
use notava_audio::{AudioCommand, MpvEngine, PlaybackQueue, PlaybackSnapshot, RepeatMode};
use notava_core::{
    check_for_update, download_and_verify_update, install_update_package, manual_upgrade_command,
    strings, AlbumOrPlaylistPage, AppDb, AppPaths, ArtistPage, HomeFeed, InnertubeClient, Lang,
    SearchFilter, SearchHit, SearchSuggestions, Song, StreamProxy, StreamResolveError, UpdateInfo,
    YtDlpResolver, YtMusicRepo,
};
use notava_lyrics::{LyricsRepository, LyricsResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tracing::{error, warn};

/// Commands emitted from GTK4 UI widgets, keyboard shortcuts, MPRIS2, or System Tray.
#[derive(Debug, Clone)]
pub enum UiCommand {
    LoadHome {
        params: Option<String>,
    },
    Search {
        query: String,
        filter: SearchFilter,
    },
    FetchSuggestions(String),
    OpenAlbumOrPlaylist(String),
    OpenArtist(String),
    PlayTracks {
        songs: Vec<Song>,
        start_index: usize,
    },
    PlaySongWithRadio(Song),
    PlayNext(Song),
    AddToQueue(Song),
    JumpToQueueIndex(usize),
    MoveQueueItem {
        from: usize,
        to: usize,
    },
    RemoveQueueItem(usize),
    TogglePause,
    Pause,
    Resume,
    Next,
    Previous,
    SeekAbsolute(f64),
    SeekRelative(f64),
    SetVolume(f64),
    ToggleShuffle,
    CycleRepeat,
    LoadRelated(Song),
    LoadLyrics(Song),
    CheckYtDlp,
    CheckForUpdates {
        manual: bool,
    },
    InstallUpdate(UpdateInfo),
    RestartApp,
    SetLanguageSetting(String),
    SetMinimizeToTray(bool),
    ToggleMiniWindow,
    ToggleMainWindow,
    ShowMainWindow,
    Quit,
}

/// Events delivered back onto the GTK4 main loop.
#[derive(Debug, Clone)]
pub enum UiEvent {
    HomeLoading,
    HomeLoaded {
        feed: HomeFeed,
        active_params: Option<String>,
    },
    HomeFailed(String),
    SearchLoading,
    SearchLoaded {
        query: String,
        filter: SearchFilter,
        hits: Vec<SearchHit>,
    },
    SearchFailed(String),
    SuggestionsLoaded(SearchSuggestions),
    DetailLoading,
    AlbumOrPlaylistLoaded(AlbumOrPlaylistPage),
    ArtistLoaded(ArtistPage),
    DetailFailed(String),
    TrackChanged {
        song: Option<Song>,
        queue: Vec<Song>,
        current_index: Option<usize>,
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
    Toast(String),
    LanguageChanged(Lang),
    MinimizeToTrayChanged(bool),
    ToggleMiniWindow,
    ToggleMainWindow,
    ShowMainWindow,
    Quit,
}

/// Shared application backend orchestrating InnerTube, yt-dlp, StreamProxy, libmpv, Lyrics, MPRIS2, Tray, and Updater.
pub struct AppBackend {
    pub rt: tokio::runtime::Handle,
    pub db: AppDb,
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
    play_gen: Arc<Mutex<u64>>,
    last_ended_nonce: Arc<Mutex<u64>>,
    last_error_nonce: Arc<Mutex<u64>>,
    retried_play_gen: Arc<Mutex<u64>>,
    active_stream_url: Arc<Mutex<Option<(u64, String, String)>>>,
    prefetched_next_id: Arc<Mutex<Option<String>>>,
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
        let repo = YtMusicRepo::new(innertube.clone());
        let lyrics = LyricsRepository::new(innertube);
        let ytdlp = YtDlpResolver::new();
        let proxy = StreamProxy::start(&rt)?;
        let artwork = ArtworkLoader::new(paths.artwork_cache_dir);
        let mpv = MpvEngine::start(initial_vol)?;
        let queue = Arc::new(Mutex::new(PlaybackQueue::new()));
        let mpris = MprisHandle::spawn(cmd_tx.clone());
        let tray = TrayHandle::spawn(&rt, initial_lang, cmd_tx);

        let backend = Arc::new(Self {
            rt: rt.clone(),
            db,
            repo,
            ytdlp,
            proxy,
            cache_dir: paths.cache_dir,
            lyrics,
            artwork,
            mpv,
            queue,
            mpris,
            tray,
            event_tx,
            lang: Arc::new(Mutex::new(initial_lang)),
            play_gen: Arc::new(Mutex::new(0)),
            last_ended_nonce: Arc::new(Mutex::new(0)),
            last_error_nonce: Arc::new(Mutex::new(0)),
            retried_play_gen: Arc::new(Mutex::new(0)),
            active_stream_url: Arc::new(Mutex::new(None)),
            prefetched_next_id: Arc::new(Mutex::new(None)),
        });

        // Bridge libmpv playback snapshots to GTK4 UI + MPRIS2 + Tray + automatic advance / retry
        let b = backend.clone();
        rt.spawn(async move {
            let mut rx = b.mpv.subscribe();
            let mut last_playing = false;
            loop {
                let snap = rx.borrow_and_update().clone();
                b.mpris.send(MprisUpdate::Snapshot(snap.clone()));
                if snap.playing != last_playing {
                    last_playing = snap.playing;
                    let title = b
                        .queue
                        .lock()
                        .ok()
                        .and_then(|q| {
                            q.current_track()
                                .map(|s| format!("{} — {}", s.title, s.artist))
                        })
                        .unwrap_or_else(|| "Notava".into());
                    b.tray.update_state(&b.rt, snap.playing, true, title);
                }

                // Trigger gapless pre-fetch near the end of track
                if snap.duration_secs > 15.0 && snap.duration_secs - snap.position_secs <= 12.0 {
                    b.maybe_prefetch_next();
                }

                // Handle track EOF advancement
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
                    b.advance_track(true);
                }

                // Gate error handling on error_nonce to prevent repeated toast spam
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
                    let current_song = b
                        .queue
                        .lock()
                        .ok()
                        .and_then(|q| q.current_track().cloned());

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
                            notava_core::strings(b.current_lang()).stream_error_prefix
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

    pub fn minimize_to_tray(&self) -> bool {
        self.db.get_bool("minimize_to_tray", true)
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
    }

    fn next_play_gen(&self) -> u64 {
        let mut g = self.play_gen.lock().expect("play_gen lock");
        *g += 1;
        *g
    }

    fn current_play_gen(&self) -> u64 {
        self.play_gen.lock().map(|g| *g).unwrap_or(0)
    }

    fn start_song(self: &Arc<Self>, song: Song) {
        let gen = self.next_play_gen();
        if let Ok(mut p) = self.prefetched_next_id.lock() {
            *p = None;
        }
        if let Ok(mut active) = self.active_stream_url.lock() {
            *active = None;
        }
        if let Ok(q) = self.queue.lock() {
            self.emit(UiEvent::TrackChanged {
                song: Some(song.clone()),
                queue: q.tracks().to_vec(),
                current_index: q.current_index(),
            });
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
                        StreamResolveError::YtDlpMissing => notava_core::strings(b.current_lang())
                            .ytdlp_missing_banner
                            .to_string(),
                        other => format!(
                            "{} {other}",
                            notava_core::strings(b.current_lang()).stream_error_prefix
                        ),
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
            let _ = b.ytdlp.resolve_audio_stream(&song.video_id).await;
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

    pub fn handle(self: &Arc<Self>, cmd: UiCommand) {
        match cmd {
            UiCommand::LoadHome { params } => {
                let b = self.clone();
                self.emit(UiEvent::HomeLoading);
                self.rt.spawn(async move {
                    match b.repo.home(params.as_deref()).await {
                        Ok(feed) => b.emit(UiEvent::HomeLoaded {
                            feed,
                            active_params: params,
                        }),
                        Err(e) => {
                            warn!("Home fetch failed: {e}");
                            b.emit(UiEvent::HomeFailed(e.to_string()));
                        }
                    }
                });
            }
            UiCommand::Search { query, filter } => {
                let q = query.trim().to_string();
                if q.is_empty() {
                    return;
                }
                let _ = self.db.push_search_history(&q);
                let b = self.clone();
                self.emit(UiEvent::SearchLoading);
                self.rt.spawn(async move {
                    match b.repo.search(&q, filter).await {
                        Ok(hits) => b.emit(UiEvent::SearchLoaded {
                            query: q,
                            filter,
                            hits,
                        }),
                        Err(e) => b.emit(UiEvent::SearchFailed(e.to_string())),
                    }
                });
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
                        Ok(page) => b.emit(UiEvent::AlbumOrPlaylistLoaded(page)),
                        Err(e) => b.emit(UiEvent::DetailFailed(e.to_string())),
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
                        notava_core::strings(self.current_lang())
                            .added_play_next
                            .to_string(),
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
                        notava_core::strings(self.current_lang())
                            .added_queue
                            .to_string(),
                    ));
                }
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
                if let Ok(mut q) = self.queue.lock() {
                    q.remove(idx);
                }
                self.emit_queue();
            }
            UiCommand::TogglePause => self.mpv.send(AudioCommand::TogglePause),
            UiCommand::Pause => self.mpv.send(AudioCommand::Pause),
            UiCommand::Resume => self.mpv.send(AudioCommand::Resume),
            UiCommand::Next => self.advance_track(false),
            UiCommand::Previous => {
                let snap = self.mpv.snapshot();
                if snap.position_secs > 4.0 {
                    self.mpv.send(AudioCommand::SeekAbsolute(0.0));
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
            UiCommand::SeekAbsolute(secs) => self.mpv.send(AudioCommand::SeekAbsolute(secs)),
            UiCommand::SeekRelative(delta) => self.mpv.send(AudioCommand::SeekRelative(delta)),
            UiCommand::SetVolume(vol) => {
                let clamped = vol.clamp(0.0, 100.0);
                let _ = self.db.set_f64("volume", clamped);
                self.mpv.send(AudioCommand::SetVolume(clamped));
            }
            UiCommand::ToggleShuffle => {
                if let Ok(mut q) = self.queue.lock() {
                    let next = !q.shuffle();
                    q.set_shuffle(next);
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
                        video_id: song.video_id,
                        lyrics: Some(cached),
                    });
                    return;
                }
                let vid = song.video_id.clone();
                self.emit(UiEvent::LyricsLoading(vid.clone()));
                let b = self.clone();
                self.rt.spawn(async move {
                    let lyrics = b.lyrics.fetch(&song).await;
                    b.emit(UiEvent::LyricsLoaded {
                        video_id: vid,
                        lyrics,
                    });
                });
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
                let bin = if std::path::Path::new("/usr/bin/notava").is_file() {
                    PathBuf::from("/usr/bin/notava")
                } else {
                    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("notava"))
                };
                if let Err(e) = std::process::Command::new(&bin).spawn() {
                    warn!("Failed to spawn updated binary {}: {e}", bin.display());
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
            }
            UiCommand::SetMinimizeToTray(enabled) => {
                let _ = self.db.set_bool("minimize_to_tray", enabled);
                self.emit(UiEvent::MinimizeToTrayChanged(enabled));
            }
            UiCommand::ToggleMiniWindow => self.emit(UiEvent::ToggleMiniWindow),
            UiCommand::ToggleMainWindow => self.emit(UiEvent::ToggleMainWindow),
            UiCommand::ShowMainWindow => self.emit(UiEvent::ShowMainWindow),
            UiCommand::Quit => {
                self.mpv.send(AudioCommand::Shutdown);
                self.mpris.send(MprisUpdate::Shutdown);
                self.emit(UiEvent::Quit);
            }
        }
    }
}
