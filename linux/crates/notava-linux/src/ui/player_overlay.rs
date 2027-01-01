use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::{
    art_widget, attach_song_context_menu, format_time, load_picture_with_palette,
};
use crate::ui::mesh_gradient::{MeshGradientWidget, MeshPalette};
use gtk4::glib;
use gtk4::prelude::*;
use notava_ai::SongAiReport;
use notava_audio::{PlaybackSnapshot, RepeatMode};
use notava_core::{strings, Lang, Song};
use notava_lyrics::{align_annotations_to_lines, GeniusAnnotation, LyricsResult};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerPane {
    Lyrics,
    Queue,
    Related,
    Ai,
}

#[derive(Clone)]
pub struct PlayerOverlay {
    pub root: gtk4::Overlay,
    mesh: MeshGradientWidget,
    cover_frame: gtk4::Box,
    cover: gtk4::Picture,
    title_label: gtk4::Label,
    artist_label: gtk4::Label,
    title_btn: gtk4::Button,
    artist_btn: gtk4::Button,
    like_btn: gtk4::Button,
    download_btn: gtk4::Button,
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
    tab_ai_btn: gtk4::Button,
    pane_stack: gtk4::Stack,
    lyrics_box: gtk4::Box,
    lyrics_scroll: gtk4::ScrolledWindow,
    queue_box: gtk4::Box,
    related_heading: gtk4::Label,
    related_scroll: gtk4::ScrolledWindow,
    related_content: gtk4::Box,
    ai_content: gtk4::Box,
    active_pane: Rc<RefCell<PlayerPane>>,
    current_song: Rc<RefCell<Option<Song>>>,
    current_lyrics: Rc<RefCell<Option<LyricsResult>>>,
    genius_map: Rc<RefCell<HashMap<usize, GeniusAnnotation>>>,
    lyric_labels: Rc<RefCell<Vec<gtk4::Label>>>,
    lyric_buttons: Rc<RefCell<Vec<gtk4::Button>>>,
    active_lyric_idx: Rc<Cell<Option<usize>>>,
    seeking: Rc<Cell<bool>>,
    suppress_vol_signal: Rc<Cell<bool>>,
    last_related_vid: Rc<RefCell<Option<String>>>,
    is_liked: Rc<Cell<bool>>,
    reduce_anim: Rc<Cell<bool>>,
    last_playing_anim: Rc<Cell<bool>>,
    cmd_tx: async_channel::Sender<UiCommand>,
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

        let mesh = MeshGradientWidget::new(MeshPalette::default());
        root.set_child(Some(&mesh.widget));

        let scrim = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        scrim.add_css_class("notava-player-scrim");
        scrim.set_hexpand(true);
        scrim.set_vexpand(true);

        // Top bar with dismiss chevron + quick actions
        let top_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        top_bar.set_margin_start(22);
        top_bar.set_margin_end(22);
        top_bar.set_margin_top(14);
        let close_btn = gtk4::Button::from_icon_name("notava-down-symbolic");
        close_btn.add_css_class("flat");
        close_btn.set_tooltip_text(Some(s.close_player));
        close_btn.connect_clicked(move |_| on_close());
        top_bar.append(&close_btn);
        let spacer_top = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        spacer_top.set_hexpand(true);
        top_bar.append(&spacer_top);

        let current_song: Rc<RefCell<Option<Song>>> = Rc::new(RefCell::new(None));
        let is_liked = Rc::new(Cell::new(false));
        let reduce_anim = Rc::new(Cell::new(false));
        let last_playing_anim = Rc::new(Cell::new(false));

        let eq_btn = gtk4::Button::from_icon_name("notava-eq-symbolic");
        eq_btn.add_css_class("flat");
        eq_btn.set_tooltip_text(Some(s.nav_equalizer));
        let tx = cmd_tx.clone();
        eq_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::OpenEqualizer);
        });
        top_bar.append(&eq_btn);
        scrim.append(&top_bar);

        // Two-column Apple Music landscape layout
        let columns = gtk4::Box::new(gtk4::Orientation::Horizontal, 44);
        columns.set_hexpand(true);
        columns.set_vexpand(true);
        columns.set_margin_start(48);
        columns.set_margin_end(48);
        columns.set_margin_top(8);
        columns.set_margin_bottom(30);

        // Left column: artwork with spring play/pause scale, metadata, scrubber, transport, volume
        let left = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        left.set_valign(gtk4::Align::Center);
        left.set_halign(gtk4::Align::Center);
        left.set_size_request(380, -1);

        let cover_frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        cover_frame.set_size_request(340, 340);
        cover_frame.set_halign(gtk4::Align::Center);
        cover_frame.set_valign(gtk4::Align::Center);
        let cover = gtk4::Picture::new();
        cover.set_content_fit(gtk4::ContentFit::Cover);
        cover.set_can_shrink(true);
        cover.set_size_request(308, 308);
        cover.set_halign(gtk4::Align::Center);
        cover.set_valign(gtk4::Align::Center);
        cover.add_css_class("notava-art-large");
        cover.set_overflow(gtk4::Overflow::Hidden);
        cover_frame.append(&cover);
        left.append(&cover_frame);

        let meta_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        meta_row.set_margin_top(4);
        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        meta.set_hexpand(true);

        let title_label = gtk4::Label::new(Some(s.nothing_playing));
        title_label.add_css_class("notava-player-title");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_label.set_max_width_chars(22);
        let title_btn = gtk4::Button::new();
        title_btn.add_css_class("flat");
        title_btn.add_css_class("notava-link-btn");
        title_btn.set_halign(gtk4::Align::Start);
        title_btn.set_child(Some(&title_label));
        {
            let cs = current_song.clone();
            let tx = cmd_tx.clone();
            title_btn.connect_clicked(move |_| {
                let aid = cs.borrow().as_ref().and_then(|s| s.album_id.clone());
                if let Some(id) = aid {
                    let _ = tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(id));
                }
            });
        }

        let artist_label = gtk4::Label::new(Some(""));
        artist_label.add_css_class("notava-player-artist");
        artist_label.set_halign(gtk4::Align::Start);
        artist_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        artist_label.set_max_width_chars(26);
        let artist_btn = gtk4::Button::new();
        artist_btn.add_css_class("flat");
        artist_btn.add_css_class("notava-link-btn");
        artist_btn.set_halign(gtk4::Align::Start);
        artist_btn.set_child(Some(&artist_label));
        {
            let cs = current_song.clone();
            let tx = cmd_tx.clone();
            artist_btn.connect_clicked(move |_| {
                let arid = cs.borrow().as_ref().and_then(|s| s.artist_id.clone());
                if let Some(id) = arid {
                    let _ = tx.send_blocking(UiCommand::OpenArtist(id));
                }
            });
        }

        meta.append(&title_btn);
        meta.append(&artist_btn);
        meta_row.append(&meta);

        let like_btn = gtk4::Button::from_icon_name("notava-heart-symbolic");
        like_btn.add_css_class("flat");
        like_btn.set_valign(gtk4::Align::Center);
        like_btn.set_tooltip_text(Some(s.like_song));
        {
            let cs = current_song.clone();
            let tx = cmd_tx.clone();
            like_btn.connect_clicked(move |_| {
                if let Some(song) = cs.borrow().clone() {
                    let _ = tx.send_blocking(UiCommand::ToggleLike(song));
                }
            });
        }
        let download_btn = gtk4::Button::from_icon_name("notava-download-symbolic");
        download_btn.add_css_class("flat");
        download_btn.set_valign(gtk4::Align::Center);
        download_btn.set_tooltip_text(Some(s.download_song));
        {
            let cs = current_song.clone();
            let tx = cmd_tx.clone();
            download_btn.connect_clicked(move |_| {
                if let Some(song) = cs.borrow().clone() {
                    let _ = tx.send_blocking(UiCommand::DownloadSong(song));
                }
            });
        }
        meta_row.append(&like_btn);
        meta_row.append(&download_btn);
        left.append(&meta_row);

        // Seek bar (fixes stuck dragging via connect_cancel + connect_change_value)
        let seeking = Rc::new(Cell::new(false));
        let seek_scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 0.5);
        seek_scale.set_draw_value(false);
        seek_scale.set_hexpand(true);
        let sk = gtk4::GestureClick::new();
        {
            let sf = seeking.clone();
            sk.connect_pressed(move |_, _, _, _| sf.set(true));
            let sf = seeking.clone();
            sk.connect_cancel(move |_, _| sf.set(false));
            let sf = seeking.clone();
            sk.connect_stopped(move |_| sf.set(false));
            let sf = seeking.clone();
            let sc = seek_scale.clone();
            let tx = cmd_tx.clone();
            sk.connect_released(move |_, _, _, _| {
                sf.set(false);
                let _ = tx.send_blocking(UiCommand::SeekAbsolute(sc.value()));
            });
        }
        seek_scale.add_controller(sk);
        {
            let tx = cmd_tx.clone();
            let sf = seeking.clone();
            seek_scale.connect_change_value(move |_, _, val| {
                if !sf.get() {
                    let _ = tx.send_blocking(UiCommand::SeekAbsolute(val));
                }
                glib::Propagation::Proceed
            });
        }
        left.append(&seek_scale);

        let times = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let elapsed_lbl = gtk4::Label::new(Some("0:00"));
        elapsed_lbl.add_css_class("notava-time-label");
        let t_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        t_spacer.set_hexpand(true);
        let duration_lbl = gtk4::Label::new(Some("0:00"));
        duration_lbl.add_css_class("notava-time-label");
        times.append(&elapsed_lbl);
        times.append(&t_spacer);
        times.append(&duration_lbl);
        left.append(&times);

        // Transport row with valign(Center) so shuffle/repeat never stretch to 58px
        let transport = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
        transport.set_halign(gtk4::Align::Center);
        transport.set_valign(gtk4::Align::Center);
        transport.set_margin_top(6);

        let shuffle_btn = gtk4::Button::from_icon_name("notava-shuffle-symbolic");
        shuffle_btn.add_css_class("flat");
        shuffle_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            shuffle_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::ToggleShuffle);
            });
        }
        let prev_btn = gtk4::Button::from_icon_name("notava-prev-symbolic");
        prev_btn.add_css_class("flat");
        prev_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            prev_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::Previous);
            });
        }
        let play_btn = gtk4::Button::from_icon_name("notava-play-symbolic");
        play_btn.add_css_class("notava-play-btn-lg");
        play_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            play_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::TogglePause);
            });
        }
        let next_btn = gtk4::Button::from_icon_name("notava-next-symbolic");
        next_btn.add_css_class("flat");
        next_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            next_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::Next);
            });
        }
        let repeat_btn = gtk4::Button::from_icon_name("notava-repeat-symbolic");
        repeat_btn.add_css_class("flat");
        repeat_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            repeat_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::CycleRepeat);
            });
        }

        transport.append(&shuffle_btn);
        transport.append(&prev_btn);
        transport.append(&play_btn);
        transport.append(&next_btn);
        transport.append(&repeat_btn);
        left.append(&transport);

        // Volume row
        let vol_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        vol_row.set_margin_top(6);
        let vol_icon = gtk4::Image::from_icon_name("notava-volume-symbolic");
        let volume_scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 1.0);
        volume_scale.set_draw_value(false);
        volume_scale.set_hexpand(true);
        let suppress_vol_signal = Rc::new(Cell::new(false));
        {
            let sup = suppress_vol_signal.clone();
            let tx = cmd_tx.clone();
            volume_scale.connect_value_changed(move |sc| {
                if !sup.get() {
                    let _ = tx.send_blocking(UiCommand::SetVolume(sc.value()));
                }
            });
        }
        vol_row.append(&vol_icon);
        vol_row.append(&volume_scale);
        left.append(&vol_row);
        columns.append(&left);

        // Right column: 4-tab pill bar + Stack (Lyrics / Queue / Related / AI)
        let right = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        right.set_hexpand(true);
        right.set_vexpand(true);

        let tab_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        tab_bar.set_halign(gtk4::Align::Center);
        let tab_lyrics_btn = gtk4::Button::with_label(s.tab_lyrics);
        let tab_queue_btn = gtk4::Button::with_label(s.tab_queue);
        let tab_related_btn = gtk4::Button::with_label(s.tab_related);
        let tab_ai_btn = gtk4::Button::with_label(s.tab_ai);
        for b in [
            &tab_lyrics_btn,
            &tab_queue_btn,
            &tab_related_btn,
            &tab_ai_btn,
        ] {
            b.add_css_class("flat");
            b.add_css_class("notava-player-tab");
            tab_bar.append(b);
        }
        tab_lyrics_btn.add_css_class("notava-player-tab-active");
        right.append(&tab_bar);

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
        let lyrics_box = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        lyrics_box.set_margin_top(24);
        lyrics_box.set_margin_bottom(80);
        lyrics_scroll.set_child(Some(&lyrics_box));
        pane_stack.add_named(&lyrics_scroll, Some("lyrics"));

        // Queue pane
        let queue_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let queue_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        queue_scroll.set_child(Some(&queue_box));
        pane_stack.add_named(&queue_scroll, Some("queue"));

        // Related pane
        let related_wrap = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        let related_heading = gtk4::Label::new(Some(s.you_might_also_like));
        related_heading.add_css_class("notava-shelf-title");
        related_heading.set_halign(gtk4::Align::Start);
        related_wrap.append(&related_heading);
        let related_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let related_content = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        related_scroll.set_child(Some(&related_content));
        related_wrap.append(&related_scroll);
        pane_stack.add_named(&related_wrap, Some("related"));

        // AI Summary pane
        let ai_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let ai_content = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        ai_content.set_margin_top(12);
        ai_scroll.set_child(Some(&ai_content));
        pane_stack.add_named(&ai_scroll, Some("ai"));

        pane_stack.set_visible_child_name("lyrics");
        right.append(&pane_stack);
        columns.append(&right);
        scrim.append(&columns);
        root.add_overlay(&scrim);

        let overlay = Self {
            root,
            mesh,
            cover_frame,
            cover,
            title_label,
            artist_label,
            title_btn,
            artist_btn,
            like_btn,
            download_btn,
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
            tab_ai_btn,
            pane_stack,
            lyrics_box,
            lyrics_scroll,
            queue_box,
            related_heading,
            related_scroll,
            related_content,
            ai_content,
            active_pane: Rc::new(RefCell::new(PlayerPane::Lyrics)),
            current_song,
            current_lyrics: Rc::new(RefCell::new(None)),
            genius_map: Rc::new(RefCell::new(HashMap::new())),
            lyric_labels: Rc::new(RefCell::new(Vec::new())),
            lyric_buttons: Rc::new(RefCell::new(Vec::new())),
            active_lyric_idx: Rc::new(Cell::new(None)),
            seeking,
            suppress_vol_signal,
            last_related_vid: Rc::new(RefCell::new(None)),
            is_liked,
            reduce_anim,
            last_playing_anim,
            cmd_tx,
        };

        for (pane, btn) in [
            (PlayerPane::Lyrics, overlay.tab_lyrics_btn.clone()),
            (PlayerPane::Queue, overlay.tab_queue_btn.clone()),
            (PlayerPane::Related, overlay.tab_related_btn.clone()),
            (PlayerPane::Ai, overlay.tab_ai_btn.clone()),
        ] {
            let ov = overlay.clone();
            btn.connect_clicked(move |_| ov.show_pane(pane));
        }

        overlay.render_ai_prompt(lang);
        overlay
    }

    pub fn set_reduce_animations(&self, reduce: bool) {
        self.reduce_anim.set(reduce);
        self.mesh.set_reduce_animations(reduce);
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.tab_lyrics_btn.set_label(s.tab_lyrics);
        self.tab_queue_btn.set_label(s.tab_queue);
        self.tab_related_btn.set_label(s.tab_related);
        self.tab_ai_btn.set_label(s.tab_ai);
        self.related_heading.set_text(s.you_might_also_like);
        self.like_btn.set_tooltip_text(Some(if self.is_liked.get() {
            s.unlike_song
        } else {
            s.like_song
        }));
        self.download_btn.set_tooltip_text(Some(s.download_song));
        if self.current_song.borrow().is_none() {
            self.title_label.set_text(s.nothing_playing);
        }
        self.render_ai_prompt(lang);
    }

    pub fn set_liked(&self, liked: bool, lang: Lang) {
        self.is_liked.set(liked);
        let s = strings(lang);
        if liked {
            self.like_btn.set_icon_name("notava-heart-filled-symbolic");
            self.like_btn.add_css_class("notava-liked-btn");
            self.like_btn.set_tooltip_text(Some(s.unlike_song));
        } else {
            self.like_btn.set_icon_name("notava-heart-symbolic");
            self.like_btn.remove_css_class("notava-liked-btn");
            self.like_btn.set_tooltip_text(Some(s.like_song));
        }
    }

    pub fn show_pane(&self, pane: PlayerPane) {
        *self.active_pane.borrow_mut() = pane;
        for (p, btn) in [
            (PlayerPane::Lyrics, &self.tab_lyrics_btn),
            (PlayerPane::Queue, &self.tab_queue_btn),
            (PlayerPane::Related, &self.tab_related_btn),
            (PlayerPane::Ai, &self.tab_ai_btn),
        ] {
            if p == pane {
                btn.add_css_class("notava-player-tab-active");
            } else {
                btn.remove_css_class("notava-player-tab-active");
            }
        }
        let name = match pane {
            PlayerPane::Lyrics => "lyrics",
            PlayerPane::Queue => "queue",
            PlayerPane::Related => "related",
            PlayerPane::Ai => "ai",
        };
        self.pane_stack.set_visible_child_name(name);

        if let Some(song) = self.current_song.borrow().clone() {
            match pane {
                PlayerPane::Related
                    if self.last_related_vid.borrow().as_deref()
                        != Some(song.video_id.as_str()) =>
                {
                    let _ = self.cmd_tx.send_blocking(UiCommand::LoadRelated(song));
                }
                PlayerPane::Lyrics if self.current_lyrics.borrow().is_none() => {
                    let _ = self.cmd_tx.send_blocking(UiCommand::LoadLyrics(song));
                }
                _ => {}
            }
        }
    }

    pub fn update_track(
        &self,
        song: Option<&Song>,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        lang: Lang,
    ) {
        let s = strings(lang);
        *self.current_song.borrow_mut() = song.cloned();
        *self.current_lyrics.borrow_mut() = None;
        self.genius_map.borrow_mut().clear();
        self.lyric_labels.borrow_mut().clear();
        self.lyric_buttons.borrow_mut().clear();
        self.active_lyric_idx.set(None);
        *self.last_related_vid.borrow_mut() = None;
        self.render_ai_prompt(lang);

        if let Some(track) = song {
            self.title_label.set_text(&track.title);
            self.artist_label.set_text(&track.artist);
            // Keep title/artist clickable when linked, but NEVER grayed out when unlinked
            self.title_btn
                .set_cursor_from_name(if track.album_id.is_some() {
                    Some("pointer")
                } else {
                    None
                });
            self.artist_btn
                .set_cursor_from_name(if track.artist_id.is_some() {
                    Some("pointer")
                } else {
                    None
                });
            self.download_btn.set_visible(track.local_path.is_none());

            let mesh = self.mesh.clone();
            load_picture_with_palette(
                rt,
                artwork,
                &self.cover,
                track.high_res_thumbnail(),
                move |p| {
                    mesh.set_palette(p);
                },
            );
            let _ = self
                .cmd_tx
                .send_blocking(UiCommand::LoadLyrics(track.clone()));
            if *self.active_pane.borrow() == PlayerPane::Related {
                let _ = self
                    .cmd_tx
                    .send_blocking(UiCommand::LoadRelated(track.clone()));
            }
        } else {
            self.title_label.set_text(s.nothing_playing);
            self.artist_label.set_text("");
            self.cover
                .set_paintable(Option::<&gtk4::gdk::Texture>::None);
            self.mesh.set_palette(MeshPalette::default());
        }
    }

    pub fn update_snapshot(&self, snap: &PlaybackSnapshot) {
        self.play_btn.set_icon_name(if snap.playing {
            "notava-pause-symbolic"
        } else {
            "notava-play-symbolic"
        });
        // Signature Apple Music play/pause artwork scale animation
        if snap.playing != self.last_playing_anim.get() {
            self.last_playing_anim.set(snap.playing);
            self.animate_cover_scale(snap.playing);
        }

        if !self.seeking.get() && snap.duration_secs > 0.0 {
            self.seek_scale.set_range(0.0, snap.duration_secs);
            self.seek_scale
                .set_value(snap.position_secs.min(snap.duration_secs));
        }
        self.elapsed_lbl.set_text(&format_time(snap.position_secs));
        self.duration_lbl.set_text(&format_time(snap.duration_secs));
        self.suppress_vol_signal.set(true);
        self.volume_scale.set_value(snap.volume);
        self.suppress_vol_signal.set(false);

        self.highlight_active_lyric((snap.position_secs * 1000.0) as u64);
    }

    fn animate_cover_scale(&self, playing: bool) {
        let target = if playing { 336.0 } else { 296.0 };
        if self.reduce_anim.get() {
            let sz = target as i32;
            self.cover.set_size_request(sz, sz);
            return;
        }
        let start = self.cover.height().max(260) as f64;
        let start_us = glib::monotonic_time();
        let dur_us = 280_000.0;
        let cov = self.cover.clone();
        self.cover_frame.add_tick_callback(move |_, _| {
            let raw = ((glib::monotonic_time() - start_us) as f64 / dur_us).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - raw).powi(3);
            let sz = (start + (target - start) * eased).round() as i32;
            cov.set_size_request(sz, sz);
            if raw >= 1.0 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    pub fn update_modes(&self, shuffle: bool, repeat: RepeatMode) {
        if shuffle {
            self.shuffle_btn.add_css_class("notava-toggle-active");
        } else {
            self.shuffle_btn.remove_css_class("notava-toggle-active");
        }
        match repeat {
            RepeatMode::Off => {
                self.repeat_btn.remove_css_class("notava-toggle-active");
                self.repeat_btn.set_icon_name("notava-repeat-symbolic");
            }
            RepeatMode::All => {
                self.repeat_btn.add_css_class("notava-toggle-active");
                self.repeat_btn.set_icon_name("notava-repeat-symbolic");
            }
            RepeatMode::One => {
                self.repeat_btn.add_css_class("notava-toggle-active");
                self.repeat_btn.set_icon_name("notava-repeat-one-symbolic");
            }
        }
    }

    pub fn set_lyrics_loading(&self, lang: Lang) {
        self.clear_lyrics();
        let lbl = gtk4::Label::new(Some(strings(lang).lyrics_loading));
        lbl.add_css_class("notava-card-sub");
        lbl.set_margin_top(64);
        self.lyrics_box.append(&lbl);
    }

    pub fn render_lyrics(&self, lyrics: Option<LyricsResult>, lang: Lang) {
        let s = strings(lang);
        self.clear_lyrics();
        *self.current_lyrics.borrow_mut() = lyrics.clone();

        let Some(res) = lyrics else {
            let lbl = gtk4::Label::new(Some(s.lyrics_empty));
            lbl.add_css_class("notava-card-sub");
            lbl.set_margin_top(64);
            self.lyrics_box.append(&lbl);
            return;
        };

        let src_lbl = gtk4::Label::new(Some(&format!(
            "{} {}",
            s.lyrics_source_prefix,
            res.provider.display_name()
        )));
        src_lbl.add_css_class("notava-card-sub");
        src_lbl.set_halign(gtk4::Align::Start);
        src_lbl.set_margin_start(12);
        src_lbl.set_margin_bottom(8);
        self.lyrics_box.append(&src_lbl);

        if res.lines.is_empty() {
            return;
        }

        let mut labels = Vec::new();
        let mut buttons = Vec::new();
        for line in &res.lines {
            let btn = gtk4::Button::new();
            btn.add_css_class("flat");
            btn.set_halign(gtk4::Align::Fill);
            let lbl = gtk4::Label::new(Some(&line.text));
            lbl.add_css_class("notava-lyric-line");
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_xalign(0.0);
            lbl.set_wrap(true);
            btn.set_child(Some(&lbl));

            let secs = line.time_ms as f64 / 1000.0;
            let tx = self.cmd_tx.clone();
            let gm = self.genius_map.clone();
            let cs = self.current_song.clone();
            let line_text = line.text.clone();
            let idx = buttons.len();
            btn.connect_clicked(move |b| {
                if let Some(ann) = gm.borrow().get(&idx).cloned() {
                    show_annotation_popover(b, &ann, &line_text, cs.borrow().clone(), &tx, lang);
                } else {
                    let _ = tx.send_blocking(UiCommand::SeekAbsolute(secs));
                }
            });
            // Right-click any lyric line to explain with AI
            let right_click = gtk4::GestureClick::new();
            right_click.set_button(3);
            let cs2 = self.current_song.clone();
            let tx2 = self.cmd_tx.clone();
            let lt2 = line.text.clone();
            let bw = btn.downgrade();
            right_click.connect_pressed(move |_, _, x, y| {
                if let (Some(parent), Some(song)) = (bw.upgrade(), cs2.borrow().clone()) {
                    let pop = gtk4::Popover::new();
                    pop.set_parent(&parent);
                    pop.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                    let pc = pop.clone();
                    pop.connect_closed(move |_| pc.unparent());
                    let b = gtk4::Button::with_label(strings(lang).explain_line_ai);
                    b.add_css_class("flat");
                    let p2 = pop.clone();
                    let t2 = tx2.clone();
                    let l2 = lt2.clone();
                    b.connect_clicked(move |_| {
                        p2.popdown();
                        let _ = t2.send_blocking(UiCommand::ExplainLyricLine {
                            song: song.clone(),
                            line: l2.clone(),
                        });
                    });
                    pop.set_child(Some(&b));
                    pop.popup();
                }
            });
            btn.add_controller(right_click);

            labels.push(lbl);
            buttons.push(btn.clone());
            self.lyrics_box.append(&btn);
        }
        *self.lyric_labels.borrow_mut() = labels;
        *self.lyric_buttons.borrow_mut() = buttons;
    }

    pub fn apply_genius_annotations(&self, annotations: &[GeniusAnnotation]) {
        let Some(ref res) = *self.current_lyrics.borrow() else {
            return;
        };
        let aligned = align_annotations_to_lines(annotations, &res.lines);
        *self.genius_map.borrow_mut() = aligned.clone();
        let btns = self.lyric_buttons.borrow();
        for (idx, _ann) in aligned {
            if let Some(btn) = btns.get(idx) {
                btn.add_css_class("notava-lyric-genius");
            }
        }
    }

    fn highlight_active_lyric(&self, pos_ms: u64) {
        let Some(ref res) = *self.current_lyrics.borrow() else {
            return;
        };
        if res.lines.is_empty() {
            return;
        }
        let mut active = 0usize;
        for (i, line) in res.lines.iter().enumerate() {
            if pos_ms >= line.time_ms {
                active = i;
            } else {
                break;
            }
        }

        let labels = self.lyric_labels.borrow();
        let prev = self.active_lyric_idx.get();
        if prev != Some(active) {
            if let Some(p) = prev {
                if let Some(lbl) = labels.get(p) {
                    lbl.remove_css_class("notava-lyric-line-active");
                    if let Some(line) = res.lines.get(p) {
                        lbl.set_text(&line.text);
                    }
                }
            }
            if let Some(lbl) = labels.get(active) {
                lbl.add_css_class("notava-lyric-line-active");
                // Smooth auto-scroll active line toward center
                if let Some(btn) = self.lyric_buttons.borrow().get(active) {
                    if let Some(bounds) = btn.compute_bounds(&self.lyrics_box) {
                        let adj = self.lyrics_scroll.vadjustment();
                        let target = (bounds.y() as f64 - adj.page_size() * 0.36).max(0.0);
                        adj.set_value(target.min((adj.upper() - adj.page_size()).max(0.0)));
                    }
                }
            }
            self.active_lyric_idx.set(Some(active));
        }

        // Progressive word-by-word karaoke highlight on active line when word timings exist
        if let (Some(line), Some(lbl)) = (res.lines.get(active), labels.get(active)) {
            if !line.words.is_empty() {
                let mut markup = String::new();
                for w in &line.words {
                    let esc = glib::markup_escape_text(&w.text);
                    if pos_ms >= w.start_ms {
                        markup.push_str(&format!("<span foreground=\"#FFFFFF\">{esc}</span>"));
                    } else {
                        markup.push_str(&format!(
                            "<span foreground=\"#FFFFFF\" alpha=\"45%\">{esc}</span>"
                        ));
                    }
                }
                lbl.set_markup(&markup);
            }
        }
    }

    pub fn render_queue(
        &self,
        queue: &[Song],
        current_idx: Option<usize>,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        lang: Lang,
    ) {
        while let Some(c) = self.queue_box.first_child() {
            self.queue_box.remove(&c);
        }
        let s = strings(lang);
        if queue.is_empty() {
            let lbl = gtk4::Label::new(Some(s.queue_empty));
            lbl.add_css_class("notava-card-sub");
            lbl.set_margin_top(48);
            self.queue_box.append(&lbl);
            return;
        }
        for (i, song) in queue.iter().enumerate() {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
            row.add_css_class("notava-track-row");
            let jump = gtk4::Button::new();
            jump.add_css_class("flat");
            jump.set_hexpand(true);
            let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
            inner.append(&art_widget(
                rt,
                artwork,
                song.thumbnail_url.clone(),
                40,
                "notava-art-row",
            ));
            let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
            let t = gtk4::Label::new(Some(&song.title));
            t.add_css_class("notava-track-title");
            if current_idx == Some(i) {
                t.add_css_class("notava-toggle-active");
            }
            t.set_halign(gtk4::Align::Start);
            t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let a = gtk4::Label::new(Some(&song.artist));
            a.add_css_class("notava-track-sub");
            a.set_halign(gtk4::Align::Start);
            a.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            meta.append(&t);
            meta.append(&a);
            inner.append(&meta);
            jump.set_child(Some(&inner));
            let tx = self.cmd_tx.clone();
            jump.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::JumpToQueueIndex(i));
            });

            let rm = gtk4::Button::from_icon_name("notava-close-symbolic");
            rm.add_css_class("flat");
            rm.set_tooltip_text(Some(s.remove_from_queue));
            let tx = self.cmd_tx.clone();
            rm.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::RemoveQueueItem(i));
            });

            row.append(&jump);
            row.append(&rm);
            self.queue_box.append(&row);
        }
    }

    pub fn set_related_loading(&self, lang: Lang) {
        self.clear_related();
        let lbl = gtk4::Label::new(Some(strings(lang).related_loading));
        lbl.add_css_class("notava-card-sub");
        self.related_content.append(&lbl);
    }

    pub fn set_related_error(&self, err: &str, lang: Lang) {
        self.clear_related();
        let lbl = gtk4::Label::new(Some(&format!("{} ({err})", strings(lang).related_error)));
        lbl.add_css_class("notava-card-sub");
        lbl.set_wrap(true);
        self.related_content.append(&lbl);
    }

    pub fn render_related(
        &self,
        video_id: &str,
        songs: &[Song],
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        lang: Lang,
    ) {
        *self.last_related_vid.borrow_mut() = Some(video_id.to_string());
        self.clear_related();
        if songs.is_empty() {
            let lbl = gtk4::Label::new(Some(strings(lang).related_empty));
            lbl.add_css_class("notava-card-sub");
            self.related_content.append(&lbl);
            return;
        }
        for song in songs {
            let btn = gtk4::Button::new();
            btn.add_css_class("flat");
            btn.add_css_class("notava-track-row");
            let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
            inner.append(&art_widget(
                rt,
                artwork,
                song.thumbnail_url.clone(),
                44,
                "notava-art-row",
            ));
            let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
            meta.set_hexpand(true);
            let t = gtk4::Label::new(Some(&song.title));
            t.add_css_class("notava-track-title");
            t.set_halign(gtk4::Align::Start);
            t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let a = gtk4::Label::new(Some(&song.artist));
            a.add_css_class("notava-track-sub");
            a.set_halign(gtk4::Align::Start);
            a.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            meta.append(&t);
            meta.append(&a);
            inner.append(&meta);
            btn.set_child(Some(&inner));

            let song_c = song.clone();
            let tx = self.cmd_tx.clone();
            btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(song_c.clone()));
            });
            attach_song_context_menu(&btn, song.clone(), lang, self.cmd_tx.clone());
            self.related_content.append(&btn);
        }
        let _ = &self.related_scroll;
    }

    pub fn render_ai_prompt(&self, lang: Lang) {
        let s = strings(lang);
        while let Some(c) = self.ai_content.first_child() {
            self.ai_content.remove(&c);
        }
        if let Some(song) = self.current_song.borrow().clone() {
            let analyze = gtk4::Button::with_label(s.ai_analyze_song);
            analyze.add_css_class("notava-accent-btn");
            analyze.set_halign(gtk4::Align::Start);
            let tx = self.cmd_tx.clone();
            let sg = song.clone();
            let lyr = self.current_lyrics.borrow().as_ref().and_then(|l| {
                if l.lines.is_empty() {
                    None
                } else {
                    Some(
                        l.lines
                            .iter()
                            .map(|ln| ln.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                }
            });
            analyze.connect_clicked(move |b| {
                b.set_sensitive(false);
                let _ = tx.send_blocking(UiCommand::RequestSongAiReport {
                    song: sg.clone(),
                    lyrics_snippet: lyr.clone(),
                });
            });
            let seed_btn = gtk4::Button::with_label(s.ai_start_dj_seed);
            seed_btn.add_css_class("notava-chip");
            seed_btn.set_halign(gtk4::Align::Start);
            let tx = self.cmd_tx.clone();
            seed_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::OpenAiDjWithSeed(song.clone()));
            });
            self.ai_content.append(&analyze);
            self.ai_content.append(&seed_btn);
        } else {
            let lbl = gtk4::Label::new(Some(s.nothing_playing));
            lbl.add_css_class("notava-card-sub");
            self.ai_content.append(&lbl);
        }
    }

    pub fn render_song_ai_report(&self, report: &SongAiReport, lang: Lang) {
        self.render_ai_prompt(lang);
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        card.add_css_class("notava-surface-card");
        let meta = gtk4::Label::new(Some(&format!(
            "✨ {} · {}",
            report.primary_genre, report.source_label
        )));
        meta.add_css_class("notava-card-sub");
        meta.set_halign(gtk4::Align::Start);
        let ov = gtk4::Label::new(Some(&report.overview));
        ov.set_wrap(true);
        ov.set_halign(gtk4::Align::Start);
        let sig = gtk4::Label::new(Some(&report.significance));
        sig.add_css_class("notava-card-sub");
        sig.set_wrap(true);
        sig.set_halign(gtk4::Align::Start);
        let ma = gtk4::Label::new(Some(&report.musical_analysis));
        ma.add_css_class("notava-card-sub");
        ma.set_wrap(true);
        ma.set_halign(gtk4::Align::Start);
        card.append(&meta);
        card.append(&ov);
        card.append(&sig);
        card.append(&ma);
        self.ai_content.append(&card);
    }

    fn clear_lyrics(&self) {
        self.lyric_labels.borrow_mut().clear();
        self.lyric_buttons.borrow_mut().clear();
        self.active_lyric_idx.set(None);
        while let Some(c) = self.lyrics_box.first_child() {
            self.lyrics_box.remove(&c);
        }
    }

    fn clear_related(&self) {
        while let Some(c) = self.related_content.first_child() {
            self.related_content.remove(&c);
        }
    }
}

fn show_annotation_popover(
    parent: &gtk4::Button,
    ann: &GeniusAnnotation,
    line_text: &str,
    song: Option<Song>,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let pop = gtk4::Popover::new();
    pop.set_parent(parent);
    let pc = pop.clone();
    pop.connect_closed(move |_| pc.unparent());

    let box_v = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    box_v.set_margin_top(10);
    box_v.set_margin_bottom(10);
    box_v.set_margin_start(12);
    box_v.set_margin_end(12);
    box_v.set_size_request(320, -1);

    let badge = gtk4::Label::new(Some(s.genius_note_title));
    badge.add_css_class("notava-genius-badge");
    badge.set_halign(gtk4::Align::Start);
    let body = gtk4::Label::new(Some(&ann.body));
    body.set_wrap(true);
    body.set_halign(gtk4::Align::Start);
    body.set_max_width_chars(44);
    box_v.append(&badge);
    box_v.append(&body);

    if let Some(sg) = song {
        let ai_b = gtk4::Button::with_label(s.explain_line_ai);
        ai_b.add_css_class("flat");
        let p2 = pop.clone();
        let tx = cmd_tx.clone();
        let lt = line_text.to_string();
        ai_b.connect_clicked(move |_| {
            p2.popdown();
            let _ = tx.send_blocking(UiCommand::ExplainLyricLine {
                song: sg.clone(),
                line: lt.clone(),
            });
        });
        box_v.append(&ai_b);
    }
    pop.set_child(Some(&box_v));
    pop.popup();
}
