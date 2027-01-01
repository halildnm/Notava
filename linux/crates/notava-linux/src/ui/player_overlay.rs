use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::{art_widget, attach_song_context_menu, format_time, load_picture};
use gtk4::glib;
use gtk4::prelude::*;
use notava_audio::{PlaybackSnapshot, RepeatMode};
use notava_core::{strings, Lang, Song};
use notava_lyrics::LyricsResult;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerPane {
    Lyrics,
    Queue,
    Related,
}

#[derive(Clone)]
pub struct PlayerOverlay {
    pub root: gtk4::Overlay,
    backdrop: gtk4::Picture,
    cover: gtk4::Picture,
    title_label: gtk4::Label,
    artist_label: gtk4::Label,
    title_btn: gtk4::Button,
    artist_btn: gtk4::Button,
    seek_scale: gtk4::Scale,
    elapsed_lbl: gtk4::Label,
    duration_lbl: gtk4::Label,
    play_btn: gtk4::Button,
    shuffle_btn: gtk4::Button,
    repeat_btn: gtk4::Button,
    volume_scale: gtk4::Scale,
    tab_lyrics_btn: gtk4::Button,
    tab_queue_btn: gtk4::Button,
    tab_related_btn: gtk4::Button,
    pane_stack: gtk4::Stack,
    lyrics_box: gtk4::Box,
    lyrics_scroll: gtk4::ScrolledWindow,
    queue_box: gtk4::Box,
    related_heading: gtk4::Label,
    related_scroll: gtk4::ScrolledWindow,
    related_content: gtk4::Box,
    active_pane: Rc<RefCell<PlayerPane>>,
    current_song: Rc<RefCell<Option<Song>>>,
    current_lyrics: Rc<RefCell<Option<LyricsResult>>>,
    lyric_labels: Rc<RefCell<Vec<gtk4::Button>>>,
    active_lyric_idx: Rc<Cell<Option<usize>>>,
    seeking: Rc<Cell<bool>>,
    suppress_vol_signal: Rc<Cell<bool>>,
    last_related_vid: Rc<RefCell<Option<String>>>,
}

impl PlayerOverlay {
    pub fn new(
        cmd_tx: async_channel::Sender<UiCommand>,
        on_close: impl Fn() + 'static,
        lang: Lang,
    ) -> Self {
        let s = strings(lang);
        let root = gtk4::Overlay::new();
        root.add_css_class("notava-player-overlay");
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_visible(false);

        let backdrop = gtk4::Picture::new();
        backdrop.set_content_fit(gtk4::ContentFit::Cover);
        backdrop.set_hexpand(true);
        backdrop.set_vexpand(true);
        backdrop.set_can_shrink(true);
        root.set_child(Some(&backdrop));

        let scrim = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        scrim.add_css_class("notava-player-scrim");
        scrim.set_hexpand(true);
        scrim.set_vexpand(true);

        // Top close bar
        let top_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        top_bar.set_margin_start(20);
        top_bar.set_margin_end(20);
        top_bar.set_margin_top(14);
        let close_btn = gtk4::Button::from_icon_name("pan-down-symbolic");
        close_btn.add_css_class("flat");
        close_btn.set_tooltip_text(Some(s.close_player));
        close_btn.connect_clicked(move |_| on_close());
        top_bar.append(&close_btn);
        scrim.append(&top_bar);

        // Split main player area
        let columns = gtk4::Box::new(gtk4::Orientation::Horizontal, 36);
        columns.set_hexpand(true);
        columns.set_vexpand(true);
        columns.set_margin_start(44);
        columns.set_margin_end(44);
        columns.set_margin_top(8);
        columns.set_margin_bottom(28);
        columns.set_valign(gtk4::Align::Fill);

        // Left column: artwork, title/artist, scrubber, transport, volume
        let left = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        left.set_valign(gtk4::Align::Center);
        left.set_halign(gtk4::Align::Center);
        left.set_size_request(360, -1);

        let cover = gtk4::Picture::new();
        cover.set_content_fit(gtk4::ContentFit::Cover);
        cover.set_size_request(330, 330);
        cover.set_halign(gtk4::Align::Center);
        cover.add_css_class("notava-art-large");
        cover.set_overflow(gtk4::Overflow::Hidden);
        left.append(&cover);

        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        meta.set_margin_top(6);
        let current_song: Rc<RefCell<Option<Song>>> = Rc::new(RefCell::new(None));

        let title_label = gtk4::Label::new(Some(s.nothing_playing));
        title_label.add_css_class("notava-player-title");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_label.set_max_width_chars(24);
        let title_btn = gtk4::Button::new();
        title_btn.add_css_class("flat");
        title_btn.add_css_class("notava-link-btn");
        title_btn.set_halign(gtk4::Align::Start);
        title_btn.set_child(Some(&title_label));
        let cs = current_song.clone();
        let tx = cmd_tx.clone();
        title_btn.connect_clicked(move |_| {
            let aid = cs.borrow().as_ref().and_then(|s| s.album_id.clone());
            if let Some(id) = aid {
                let _ = tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(id));
            }
        });

        let artist_label = gtk4::Label::new(Some(""));
        artist_label.add_css_class("notava-player-artist");
        artist_label.set_halign(gtk4::Align::Start);
        artist_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        artist_label.set_max_width_chars(28);
        let artist_btn = gtk4::Button::new();
        artist_btn.add_css_class("flat");
        artist_btn.add_css_class("notava-link-btn");
        artist_btn.set_halign(gtk4::Align::Start);
        artist_btn.set_child(Some(&artist_label));
        let cs = current_song.clone();
        let tx = cmd_tx.clone();
        artist_btn.connect_clicked(move |_| {
            let arid = cs.borrow().as_ref().and_then(|s| s.artist_id.clone());
            if let Some(id) = arid {
                let _ = tx.send_blocking(UiCommand::OpenArtist(id));
            }
        });

        meta.append(&title_btn);
        meta.append(&artist_btn);
        left.append(&meta);

        // Seek bar + timestamps
        let seeking = Rc::new(Cell::new(false));
        let seek_scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 0.5);
        seek_scale.set_draw_value(false);
        seek_scale.set_hexpand(true);
        let sk_down = gtk4::GestureClick::new();
        let s_flag = seeking.clone();
        sk_down.connect_pressed(move |_, _, _, _| s_flag.set(true));
        let s_flag = seeking.clone();
        let scale_c = seek_scale.clone();
        let tx = cmd_tx.clone();
        sk_down.connect_released(move |_, _, _, _| {
            s_flag.set(false);
            let _ = tx.send_blocking(UiCommand::SeekAbsolute(scale_c.value()));
        });
        seek_scale.add_controller(sk_down);
        left.append(&seek_scale);

        let times = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let elapsed_lbl = gtk4::Label::new(Some("0:00"));
        elapsed_lbl.add_css_class("notava-time-label");
        let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let duration_lbl = gtk4::Label::new(Some("0:00"));
        duration_lbl.add_css_class("notava-time-label");
        times.append(&elapsed_lbl);
        times.append(&spacer);
        times.append(&duration_lbl);
        left.append(&times);

        // Transport row
        let transport = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
        transport.set_halign(gtk4::Align::Center);
        transport.set_margin_top(6);

        let shuffle_btn = gtk4::Button::from_icon_name("media-playlist-shuffle-symbolic");
        shuffle_btn.add_css_class("flat");
        let tx = cmd_tx.clone();
        shuffle_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::ToggleShuffle);
        });

        let prev_btn = gtk4::Button::from_icon_name("media-skip-backward-symbolic");
        prev_btn.add_css_class("flat");
        let tx = cmd_tx.clone();
        prev_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::Previous);
        });

        let play_btn = gtk4::Button::from_icon_name("media-playback-start-symbolic");
        play_btn.add_css_class("notava-play-btn-lg");
        let tx = cmd_tx.clone();
        play_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::TogglePause);
        });

        let next_btn = gtk4::Button::from_icon_name("media-skip-forward-symbolic");
        next_btn.add_css_class("flat");
        let tx = cmd_tx.clone();
        next_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::Next);
        });

        let repeat_btn = gtk4::Button::from_icon_name("media-playlist-repeat-symbolic");
        repeat_btn.add_css_class("flat");
        let tx = cmd_tx.clone();
        repeat_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::CycleRepeat);
        });

        transport.append(&shuffle_btn);
        transport.append(&prev_btn);
        transport.append(&play_btn);
        transport.append(&next_btn);
        transport.append(&repeat_btn);
        left.append(&transport);

        // Volume row
        let vol_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        vol_row.set_margin_top(6);
        let vol_icon = gtk4::Image::from_icon_name("audio-volume-high-symbolic");
        let volume_scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 1.0);
        volume_scale.set_draw_value(false);
        volume_scale.set_hexpand(true);
        volume_scale.set_value(85.0);
        let suppress_vol_signal = Rc::new(Cell::new(false));
        let sup = suppress_vol_signal.clone();
        let tx = cmd_tx.clone();
        volume_scale.connect_value_changed(move |sc| {
            if !sup.get() {
                let _ = tx.send_blocking(UiCommand::SetVolume(sc.value()));
            }
        });
        vol_row.append(&vol_icon);
        vol_row.append(&volume_scale);
        left.append(&vol_row);

        columns.append(&left);

        // Right column: pill switcher + Lyrics / Queue / "You might also like"
        let right = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
        right.set_hexpand(true);
        right.set_vexpand(true);

        let switcher = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        switcher.add_css_class("notava-pane-switcher");
        switcher.set_halign(gtk4::Align::Start);

        let tab_lyrics_btn = gtk4::Button::with_label(s.tab_lyrics);
        tab_lyrics_btn.add_css_class("flat");
        tab_lyrics_btn.add_css_class("notava-pane-tab");

        let tab_queue_btn = gtk4::Button::with_label(s.tab_queue);
        tab_queue_btn.add_css_class("flat");
        tab_queue_btn.add_css_class("notava-pane-tab");

        let tab_related_btn = gtk4::Button::with_label(s.tab_related);
        tab_related_btn.add_css_class("flat");
        tab_related_btn.add_css_class("notava-pane-tab");
        tab_related_btn.add_css_class("notava-pane-tab-active");

        switcher.append(&tab_lyrics_btn);
        switcher.append(&tab_queue_btn);
        switcher.append(&tab_related_btn);
        right.append(&switcher);

        let pane_stack = gtk4::Stack::new();
        pane_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        pane_stack.set_transition_duration(180);
        pane_stack.set_vexpand(true);
        pane_stack.set_hexpand(true);

        // Lyrics pane
        let lyrics_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let lyrics_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        lyrics_box.set_margin_bottom(40);
        lyrics_scroll.set_child(Some(&lyrics_box));
        pane_stack.add_named(&lyrics_scroll, Some("lyrics"));

        // Queue pane
        let queue_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let queue_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        queue_box.set_margin_bottom(24);
        queue_scroll.set_child(Some(&queue_box));
        pane_stack.add_named(&queue_scroll, Some("queue"));

        // "You might also like" pane — 4-row vertically stacked, horizontally scrolling columns
        let related_pane = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        related_pane.set_valign(gtk4::Align::Center);
        let related_heading = gtk4::Label::new(Some(s.you_might_also_like));
        related_heading.add_css_class("notava-related-heading");
        related_heading.set_halign(gtk4::Align::Start);
        related_pane.append(&related_heading);

        let related_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .build();
        let related_content = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
        related_content.set_margin_bottom(8);
        related_scroll.set_child(Some(&related_content));
        related_pane.append(&related_scroll);
        pane_stack.add_named(&related_pane, Some("related"));
        pane_stack.set_visible_child_name("related");

        right.append(&pane_stack);
        columns.append(&right);
        scrim.append(&columns);
        root.add_overlay(&scrim);

        let overlay = Self {
            root,
            backdrop,
            cover,
            title_label,
            artist_label,
            title_btn,
            artist_btn,
            seek_scale,
            elapsed_lbl,
            duration_lbl,
            play_btn,
            shuffle_btn,
            repeat_btn,
            volume_scale,
            tab_lyrics_btn,
            tab_queue_btn,
            tab_related_btn,
            pane_stack,
            lyrics_box,
            lyrics_scroll,
            queue_box,
            related_heading,
            related_scroll,
            related_content,
            active_pane: Rc::new(RefCell::new(PlayerPane::Related)),
            current_song,
            current_lyrics: Rc::new(RefCell::new(None)),
            lyric_labels: Rc::new(RefCell::new(Vec::new())),
            active_lyric_idx: Rc::new(Cell::new(None)),
            seeking,
            suppress_vol_signal,
            last_related_vid: Rc::new(RefCell::new(None)),
        };

        let ov = overlay.clone();
        let tx = cmd_tx.clone();
        overlay.tab_lyrics_btn.connect_clicked(move |_| {
            ov.switch_pane(PlayerPane::Lyrics, &tx);
        });
        let ov = overlay.clone();
        let tx = cmd_tx.clone();
        overlay.tab_queue_btn.connect_clicked(move |_| {
            ov.switch_pane(PlayerPane::Queue, &tx);
        });
        let ov = overlay.clone();
        let tx = cmd_tx.clone();
        overlay.tab_related_btn.connect_clicked(move |_| {
            ov.switch_pane(PlayerPane::Related, &tx);
        });

        overlay
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.tab_lyrics_btn.set_label(s.tab_lyrics);
        self.tab_queue_btn.set_label(s.tab_queue);
        self.tab_related_btn.set_label(s.tab_related);
        self.related_heading.set_text(s.you_might_also_like);
    }

    pub fn show(&self, pane: PlayerPane, cmd_tx: &async_channel::Sender<UiCommand>) {
        self.root.set_visible(true);
        self.switch_pane(pane, cmd_tx);
    }

    pub fn hide(&self) {
        self.root.set_visible(false);
    }

    pub fn is_visible(&self) -> bool {
        self.root.is_visible()
    }

    pub fn switch_pane(&self, pane: PlayerPane, cmd_tx: &async_channel::Sender<UiCommand>) {
        *self.active_pane.borrow_mut() = pane;
        for (btn, active) in [
            (&self.tab_lyrics_btn, pane == PlayerPane::Lyrics),
            (&self.tab_queue_btn, pane == PlayerPane::Queue),
            (&self.tab_related_btn, pane == PlayerPane::Related),
        ] {
            if active {
                btn.add_css_class("notava-pane-tab-active");
            } else {
                btn.remove_css_class("notava-pane-tab-active");
            }
        }
        let name = match pane {
            PlayerPane::Lyrics => "lyrics",
            PlayerPane::Queue => "queue",
            PlayerPane::Related => "related",
        };
        self.pane_stack.set_visible_child_name(name);

        if let Some(song) = self.current_song.borrow().clone() {
            match pane {
                PlayerPane::Related => {
                    let _ = cmd_tx.send_blocking(UiCommand::LoadRelated(song));
                }
                PlayerPane::Lyrics => {
                    let _ = cmd_tx.send_blocking(UiCommand::LoadLyrics(song));
                }
                PlayerPane::Queue => {}
            }
        }
    }

    pub fn update_track(
        &self,
        song: Option<&Song>,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        *self.current_song.borrow_mut() = song.cloned();
        *self.current_lyrics.borrow_mut() = None;
        self.active_lyric_idx.set(None);

        if let Some(track) = song {
            self.title_label.set_text(&track.title);
            self.artist_label.set_text(&track.artist);
            self.title_btn.set_sensitive(track.album_id.is_some());
            self.artist_btn.set_sensitive(track.artist_id.is_some());
            let hi_res = track.high_res_thumbnail();
            load_picture(rt, artwork, &self.cover, hi_res.clone());
            if let Some(url) = hi_res {
                let weak = self.backdrop.downgrade();
                let loader = artwork.clone();
                let (tx, rx) = async_channel::bounded(1);
                rt.spawn(async move {
                    let tex = loader.load_blurred_backdrop(&url).await;
                    let _ = tx.send(tex).await;
                });
                glib::spawn_future_local(async move {
                    if let Ok(Some(tex)) = rx.recv().await {
                        if let Some(pic) = weak.upgrade() {
                            pic.set_paintable(Some(&tex));
                        }
                    }
                });
            }

            // Continuous chain discovery: when track changes while overlay is open on Related/Lyrics, auto-reload!
            if self.root.is_visible() {
                match *self.active_pane.borrow() {
                    PlayerPane::Related => {
                        let _ = cmd_tx.send_blocking(UiCommand::LoadRelated(track.clone()));
                    }
                    PlayerPane::Lyrics => {
                        let _ = cmd_tx.send_blocking(UiCommand::LoadLyrics(track.clone()));
                    }
                    PlayerPane::Queue => {}
                }
            }
        } else {
            self.title_label.set_text(s.nothing_playing);
            self.artist_label.set_text("");
            load_picture(rt, artwork, &self.cover, None);
            self.backdrop
                .set_paintable(Option::<&gtk4::gdk::Texture>::None);
        }
    }

    pub fn update_snapshot(&self, snap: &PlaybackSnapshot) {
        self.play_btn.set_icon_name(if snap.playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        });
        if !self.seeking.get() {
            let max = snap.duration_secs.max(1.0);
            self.seek_scale.set_range(0.0, max);
            self.seek_scale
                .set_value(snap.position_secs.clamp(0.0, max));
            self.elapsed_lbl.set_text(&format_time(snap.position_secs));
            self.duration_lbl.set_text(&format_time(snap.duration_secs));
        }
        self.suppress_vol_signal.set(true);
        self.volume_scale.set_value(snap.volume.clamp(0.0, 100.0));
        self.suppress_vol_signal.set(false);

        // Update active synced lyric line
        let pos_ms = (snap.position_secs * 1000.0) as u64;
        let next_idx = self
            .current_lyrics
            .borrow()
            .as_ref()
            .and_then(|l| l.active_line_index(pos_ms));
        if next_idx != self.active_lyric_idx.get() {
            let prev = self.active_lyric_idx.replace(next_idx);
            let labels = self.lyric_labels.borrow();
            if let Some(p) = prev {
                if let Some(btn) = labels.get(p) {
                    btn.remove_css_class("notava-lyric-active");
                }
            }
            if let Some(n) = next_idx {
                if let Some(btn) = labels.get(n) {
                    btn.add_css_class("notava-lyric-active");
                    // Smoothly keep active lyric visible inside scroll viewport
                    if let Some(bounds) = btn.compute_bounds(&self.lyrics_box) {
                        let adj = self.lyrics_scroll.vadjustment();
                        let page = adj.page_size();
                        let target = (bounds.y() as f64 - page * 0.35).max(0.0);
                        adj.set_value(target);
                    }
                }
            }
        }
    }

    pub fn update_modes(&self, shuffle: bool, repeat: RepeatMode) {
        if shuffle {
            self.shuffle_btn.add_css_class("notava-icon-active");
        } else {
            self.shuffle_btn.remove_css_class("notava-icon-active");
        }
        match repeat {
            RepeatMode::Off => {
                self.repeat_btn
                    .set_icon_name("media-playlist-repeat-symbolic");
                self.repeat_btn.remove_css_class("notava-icon-active");
            }
            RepeatMode::All => {
                self.repeat_btn
                    .set_icon_name("media-playlist-repeat-symbolic");
                self.repeat_btn.add_css_class("notava-icon-active");
            }
            RepeatMode::One => {
                self.repeat_btn
                    .set_icon_name("media-playlist-repeat-song-symbolic");
                self.repeat_btn.add_css_class("notava-icon-active");
            }
        }
    }

    pub fn render_queue(
        &self,
        queue: &[Song],
        current_index: Option<usize>,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        clear_box(&self.queue_box);
        if queue.is_empty() {
            let lbl = gtk4::Label::new(Some(s.queue_empty));
            lbl.add_css_class("notava-dim-label");
            lbl.set_margin_top(48);
            self.queue_box.append(&lbl);
            return;
        }
        for (idx, song) in queue.iter().enumerate() {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            row.add_css_class("notava-track-row");
            if current_index == Some(idx) {
                row.add_css_class("notava-track-row-active");
            }

            let btn = gtk4::Button::new();
            btn.add_css_class("flat");
            btn.set_hexpand(true);
            let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
            inner.append(&art_widget(
                rt,
                artwork,
                song.thumbnail_url.clone(),
                40,
                "notava-art-mini",
            ));
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
            col.set_valign(gtk4::Align::Center);
            let t = gtk4::Label::new(Some(&song.title));
            t.add_css_class("notava-track-title");
            t.set_halign(gtk4::Align::Start);
            t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let a = gtk4::Label::new(Some(&song.artist));
            a.add_css_class("notava-track-sub");
            a.set_halign(gtk4::Align::Start);
            a.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            col.append(&t);
            col.append(&a);
            inner.append(&col);
            btn.set_child(Some(&inner));
            let tx = cmd_tx.clone();
            btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::JumpToQueueIndex(idx));
            });

            let up = gtk4::Button::from_icon_name("go-up-symbolic");
            up.add_css_class("flat");
            up.set_tooltip_text(Some(s.move_up));
            up.set_sensitive(idx > 0);
            let tx = cmd_tx.clone();
            up.connect_clicked(move |_| {
                if idx > 0 {
                    let _ = tx.send_blocking(UiCommand::MoveQueueItem {
                        from: idx,
                        to: idx - 1,
                    });
                }
            });

            let rm = gtk4::Button::from_icon_name("edit-delete-symbolic");
            rm.add_css_class("flat");
            rm.set_tooltip_text(Some(s.remove_from_queue));
            let tx = cmd_tx.clone();
            rm.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::RemoveQueueItem(idx));
            });

            row.append(&btn);
            row.append(&up);
            row.append(&rm);
            self.queue_box.append(&row);
        }
    }

    pub fn set_related_loading(&self, video_id: &str, lang: Lang) {
        if self
            .current_song
            .borrow()
            .as_ref()
            .map(|s| s.video_id.as_str())
            != Some(video_id)
        {
            return;
        }
        clear_box(&self.related_content);
        let box_h = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        box_h.set_margin_top(40);
        let sp = gtk4::Spinner::new();
        sp.start();
        let lbl = gtk4::Label::new(Some(strings(lang).related_loading));
        lbl.add_css_class("notava-dim-label");
        box_h.append(&sp);
        box_h.append(&lbl);
        self.related_content.append(&box_h);
    }

    pub fn set_related_error(
        &self,
        video_id: &str,
        lang: Lang,
        cmd_tx: &async_channel::Sender<UiCommand>,
    ) {
        if self
            .current_song
            .borrow()
            .as_ref()
            .map(|s| s.video_id.as_str())
            != Some(video_id)
        {
            return;
        }
        let s = strings(lang);
        clear_box(&self.related_content);
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        col.set_margin_top(40);
        let lbl = gtk4::Label::new(Some(s.related_error));
        lbl.add_css_class("notava-dim-label");
        let retry = gtk4::Button::with_label(s.retry);
        retry.add_css_class("notava-chip");
        let cs = self.current_song.clone();
        let tx = cmd_tx.clone();
        retry.connect_clicked(move |_| {
            if let Some(song) = cs.borrow().clone() {
                let _ = tx.send_blocking(UiCommand::LoadRelated(song));
            }
        });
        col.append(&lbl);
        col.append(&retry);
        self.related_content.append(&col);
    }

    /// Renders pure YouTube Music recommendations in faithful 4-row horizontally scrolling columns.
    pub fn render_related(
        &self,
        video_id: &str,
        songs: &[Song],
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        if self
            .current_song
            .borrow()
            .as_ref()
            .map(|s| s.video_id.as_str())
            != Some(video_id)
        {
            return;
        }
        let s = strings(lang);
        if self.last_related_vid.borrow().as_deref() != Some(video_id) {
            *self.last_related_vid.borrow_mut() = Some(video_id.to_string());
            self.related_scroll.hadjustment().set_value(0.0);
        }
        clear_box(&self.related_content);
        if songs.is_empty() {
            let lbl = gtk4::Label::new(Some(s.related_empty));
            lbl.add_css_class("notava-dim-label");
            lbl.set_margin_top(40);
            self.related_content.append(&lbl);
            return;
        }

        for chunk in songs.chunks(4) {
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
            col.set_size_request(292, -1);
            for song in chunk {
                col.append(&build_related_row(song, rt, artwork, cmd_tx, lang));
            }
            self.related_content.append(&col);
        }
    }

    pub fn set_lyrics_loading(&self, video_id: &str, lang: Lang) {
        if self
            .current_song
            .borrow()
            .as_ref()
            .map(|s| s.video_id.as_str())
            != Some(video_id)
        {
            return;
        }
        clear_box(&self.lyrics_box);
        self.lyric_labels.borrow_mut().clear();
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        row.set_margin_top(48);
        let sp = gtk4::Spinner::new();
        sp.start();
        let lbl = gtk4::Label::new(Some(strings(lang).lyrics_loading));
        lbl.add_css_class("notava-dim-label");
        row.append(&sp);
        row.append(&lbl);
        self.lyrics_box.append(&row);
    }

    pub fn render_lyrics(
        &self,
        video_id: &str,
        lyrics: Option<LyricsResult>,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        if self
            .current_song
            .borrow()
            .as_ref()
            .map(|s| s.video_id.as_str())
            != Some(video_id)
        {
            return;
        }
        let s = strings(lang);
        clear_box(&self.lyrics_box);
        self.lyric_labels.borrow_mut().clear();
        self.active_lyric_idx.set(None);

        let Some(res) = lyrics else {
            *self.current_lyrics.borrow_mut() = None;
            let lbl = gtk4::Label::new(Some(s.lyrics_empty));
            lbl.add_css_class("notava-dim-label");
            lbl.set_margin_top(48);
            self.lyrics_box.append(&lbl);
            return;
        };

        let src_lbl = gtk4::Label::new(Some(&format!(
            "{} {}",
            s.lyrics_source_prefix,
            res.provider.display_name()
        )));
        src_lbl.add_css_class("notava-dim-label");
        src_lbl.set_halign(gtk4::Align::Start);
        src_lbl.set_margin_bottom(10);
        self.lyrics_box.append(&src_lbl);

        let mut btns = Vec::with_capacity(res.lines.len());
        for line in &res.lines {
            let lbl = gtk4::Label::new(Some(&line.text));
            lbl.set_wrap(true);
            lbl.set_xalign(0.0);
            lbl.set_halign(gtk4::Align::Start);

            let btn = gtk4::Button::new();
            btn.add_css_class("flat");
            btn.add_css_class("notava-lyric-line");
            btn.set_child(Some(&lbl));
            if res.synced {
                let target_secs = line.time_ms as f64 / 1000.0;
                let tx = cmd_tx.clone();
                btn.connect_clicked(move |_| {
                    let _ = tx.send_blocking(UiCommand::SeekAbsolute(target_secs));
                });
            }
            self.lyrics_box.append(&btn);
            btns.push(btn);
        }
        *self.lyric_labels.borrow_mut() = btns;
        *self.current_lyrics.borrow_mut() = Some(res);
    }
}

fn build_related_row(
    song: &Song,
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) -> gtk4::Box {
    let s = strings(lang);
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    row.add_css_class("notava-related-row");

    let play_btn = gtk4::Button::new();
    play_btn.add_css_class("flat");
    play_btn.set_hexpand(true);
    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    inner.append(&art_widget(
        rt,
        artwork,
        song.thumbnail_url.clone(),
        44,
        "notava-art-mini",
    ));
    let txt = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
    txt.set_valign(gtk4::Align::Center);
    let t = gtk4::Label::new(Some(&song.title));
    t.add_css_class("notava-track-title");
    t.set_halign(gtk4::Align::Start);
    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    t.set_max_width_chars(20);
    let a = gtk4::Label::new(Some(&song.artist));
    a.add_css_class("notava-track-sub");
    a.set_halign(gtk4::Align::Start);
    a.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    a.set_max_width_chars(20);
    txt.append(&t);
    txt.append(&a);
    inner.append(&txt);
    play_btn.set_child(Some(&inner));

    let song_c = song.clone();
    let tx = cmd_tx.clone();
    play_btn.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(song_c.clone()));
    });
    attach_song_context_menu(&play_btn, song.clone(), lang, cmd_tx.clone());

    let next_btn = gtk4::Button::from_icon_name("list-add-symbolic");
    next_btn.add_css_class("flat");
    next_btn.set_tooltip_text(Some(s.play_next));
    next_btn.set_valign(gtk4::Align::Center);
    let song_n = song.clone();
    let tx = cmd_tx.clone();
    let nb_c = next_btn.clone();
    next_btn.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::PlayNext(song_n.clone()));
        nb_c.set_icon_name("object-select-symbolic");
        let nb_reset = nb_c.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
            nb_reset.set_icon_name("list-add-symbolic");
        });
    });

    row.append(&play_btn);
    row.append(&next_btn);
    row
}

fn clear_box(b: &gtk4::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}
