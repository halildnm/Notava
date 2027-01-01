use crate::app::{AppBackend, UiCommand, UiEvent};
use crate::ui::helpers::{format_time, load_picture};
use crate::ui::mini_window::MiniWindow;
use crate::ui::pages::detail::DetailPage;
use crate::ui::pages::home::HomePage;
use crate::ui::pages::search::SearchPage;
use crate::ui::pages::settings::SettingsPage;
use crate::ui::player_overlay::{PlayerOverlay, PlayerPane};
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_audio::{PlaybackSnapshot, RepeatMode};
use notava_core::{strings, Lang, UpdateInfo};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub fn build_main_window(
    app: &adw::Application,
    backend: Arc<AppBackend>,
    cmd_tx: async_channel::Sender<UiCommand>,
    event_rx: async_channel::Receiver<UiEvent>,
) -> adw::ApplicationWindow {
    let initial_lang = backend.current_lang();
    let lang_cell = Rc::new(Cell::new(initial_lang));
    let s = strings(initial_lang);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(s.app_name)
        .default_width(1220)
        .default_height(780)
        .build();
    window.set_size_request(760, 540);
    window.add_css_class("notava-shell");

    let toast_overlay = adw::ToastOverlay::new();
    let root_overlay = gtk4::Overlay::new();
    toast_overlay.set_child(Some(&root_overlay));

    // Main vertical layout: SplitView + persistent bottom mini bar
    let shell_col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    shell_col.set_vexpand(true);
    shell_col.set_hexpand(true);

    let split_view = adw::OverlaySplitView::new();
    split_view.set_min_sidebar_width(210.0);
    split_view.set_max_sidebar_width(240.0);
    split_view.set_vexpand(true);

    // Sidebar
    let sidebar_box = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar_box.add_css_class("notava-sidebar");

    let brand_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    brand_row.set_margin_start(16);
    brand_row.set_margin_end(16);
    brand_row.set_margin_top(16);
    brand_row.set_margin_bottom(10);
    let brand_icon = gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
        "../../../../../Logo.png"
    )))
    .map(|tex| gtk4::Image::from_paintable(Some(&tex)))
    .unwrap_or_else(|_| gtk4::Image::from_icon_name("io.github.halildnm.Notava"));
    brand_icon.set_pixel_size(28);
    let brand_lbl = gtk4::Label::new(Some(s.app_name));
    brand_lbl.add_css_class("notava-brand-title");
    brand_row.append(&brand_icon);
    brand_row.append(&brand_lbl);
    sidebar_box.append(&brand_row);

    let nav_list = gtk4::ListBox::new();
    nav_list.set_selection_mode(gtk4::SelectionMode::Single);
    nav_list.add_css_class("navigation-sidebar");

    let (row_home, lbl_home) = make_nav_row("go-home-symbolic", s.nav_home, None);
    let (row_search, lbl_search) = make_nav_row("system-search-symbolic", s.nav_search, None);
    let (row_lib, lbl_lib) = make_nav_row(
        "library-music-symbolic",
        s.nav_library_soon,
        Some(s.phase_badge_p2),
    );
    let (row_dj, lbl_dj) =
        make_nav_row("starred-symbolic", s.nav_ai_dj_soon, Some(s.phase_badge_p3));
    let (row_settings, lbl_settings) = make_nav_row("emblem-system-symbolic", s.nav_settings, None);

    row_lib.set_selectable(false);
    row_lib.set_sensitive(false);
    row_dj.set_selectable(false);
    row_dj.set_sensitive(false);

    nav_list.append(&row_home);
    nav_list.append(&row_search);
    nav_list.append(&row_lib);
    nav_list.append(&row_dj);
    nav_list.append(&row_settings);
    nav_list.select_row(Some(&row_home));
    sidebar_box.append(&nav_list);

    split_view.set_sidebar(Some(&sidebar_box));

    // Content area with header bar + yt-dlp missing banner + stack
    let content_col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let header = adw::HeaderBar::new();
    let toggle_sidebar_btn = gtk4::ToggleButton::new();
    toggle_sidebar_btn.set_icon_name("sidebar-show-symbolic");
    toggle_sidebar_btn.set_active(true);
    let sv_c = split_view.clone();
    toggle_sidebar_btn.connect_toggled(move |b| {
        sv_c.set_show_sidebar(b.is_active());
    });
    header.pack_start(&toggle_sidebar_btn);
    let page_title = gtk4::Label::new(Some(s.nav_home));
    page_title.add_css_class("heading");
    header.set_title_widget(Some(&page_title));
    content_col.append(&header);

    let update_banner = adw::Banner::new("");
    update_banner.set_button_label(Some(s.update_btn));
    update_banner.set_revealed(false);
    content_col.append(&update_banner);

    let ytdlp_banner = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    ytdlp_banner.add_css_class("notava-banner-warn");
    ytdlp_banner.set_margin_start(20);
    ytdlp_banner.set_margin_end(20);
    ytdlp_banner.set_margin_top(8);
    ytdlp_banner.set_visible(false);
    let ytdlp_banner_lbl = gtk4::Label::new(Some(s.ytdlp_missing_banner));
    ytdlp_banner_lbl.set_wrap(true);
    ytdlp_banner_lbl.set_halign(gtk4::Align::Start);
    ytdlp_banner.append(&ytdlp_banner_lbl);
    content_col.append(&ytdlp_banner);

    let stack = gtk4::Stack::new();
    stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    let home_page = HomePage::new(cmd_tx.clone(), initial_lang);
    let search_page = SearchPage::new(cmd_tx.clone(), initial_lang);
    let prev_page_name = Rc::new(RefCell::new("home".to_string()));
    let stack_for_back = stack.clone();
    let prev_for_back = prev_page_name.clone();
    let detail_page = DetailPage::new(
        move || {
            let target = prev_for_back.borrow().clone();
            stack_for_back.set_visible_child_name(&target);
        },
        initial_lang,
    );
    let lang_setting = backend
        .db
        .get_setting("language")
        .unwrap_or_else(|| "auto".to_string());
    let settings_page = SettingsPage::new(
        cmd_tx.clone(),
        initial_lang,
        &lang_setting,
        backend.minimize_to_tray(),
    );

    let available_update: Rc<RefCell<Option<UpdateInfo>>> = Rc::new(RefCell::new(None));
    {
        let avail_c = available_update.clone();
        let win_c = window.clone();
        let tx_c = cmd_tx.clone();
        let lc = lang_cell.clone();
        update_banner.connect_button_clicked(move |_| {
            if let Some(info) = avail_c.borrow().clone() {
                show_update_dialog(&win_c, &info, &tx_c, lc.get());
            }
        });
    }
    {
        let sp_c = settings_page.clone();
        let win_c = window.clone();
        let tx_c = cmd_tx.clone();
        let lc = lang_cell.clone();
        settings_page.update_button().connect_clicked(move |_| {
            if let Some(info) = sp_c.pending_update() {
                show_update_dialog(&win_c, &info, &tx_c, lc.get());
            } else {
                let _ = tx_c.send_blocking(UiCommand::CheckForUpdates { manual: true });
            }
        });
    }

    stack.add_named(&home_page.root, Some("home"));
    stack.add_named(&search_page.root, Some("search"));
    stack.add_named(&detail_page.root, Some("detail"));
    stack.add_named(&settings_page.root, Some("settings"));
    stack.set_visible_child_name("home");
    content_col.append(&stack);

    split_view.set_content(Some(&content_col));
    shell_col.append(&split_view);

    // Persistent Bottom Mini Player Bar
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
    bar.add_css_class("notava-bottom-bar");
    bar.set_size_request(-1, 74);

    let bar_track_btn = gtk4::Button::new();
    bar_track_btn.add_css_class("flat");
    bar_track_btn.set_tooltip_text(Some(s.expand_player));
    let bar_track_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    bar_track_box.set_size_request(260, -1);
    let bar_art = gtk4::Picture::new();
    bar_art.set_content_fit(gtk4::ContentFit::Cover);
    bar_art.set_size_request(48, 48);
    bar_art.add_css_class("notava-art-mini");
    bar_art.set_overflow(gtk4::Overflow::Hidden);
    let bar_meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    bar_meta.set_valign(gtk4::Align::Center);
    let bar_title = gtk4::Label::new(Some(s.nothing_playing));
    bar_title.add_css_class("notava-track-title");
    bar_title.set_halign(gtk4::Align::Start);
    bar_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    bar_title.set_max_width_chars(24);
    let bar_artist = gtk4::Label::new(Some(s.pick_a_track));
    bar_artist.add_css_class("notava-track-sub");
    bar_artist.set_halign(gtk4::Align::Start);
    bar_artist.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    bar_artist.set_max_width_chars(26);
    bar_meta.append(&bar_title);
    bar_meta.append(&bar_artist);
    bar_track_box.append(&bar_art);
    bar_track_box.append(&bar_meta);
    bar_track_btn.set_child(Some(&bar_track_box));

    // Center controls + seek bar
    let center_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    center_col.set_hexpand(true);
    center_col.set_valign(gtk4::Align::Center);

    let bar_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    bar_btns.set_halign(gtk4::Align::Center);
    let bar_shuffle = gtk4::Button::from_icon_name("media-playlist-shuffle-symbolic");
    bar_shuffle.add_css_class("flat");
    let tx = cmd_tx.clone();
    bar_shuffle.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::ToggleShuffle);
    });
    let bar_prev = gtk4::Button::from_icon_name("media-skip-backward-symbolic");
    bar_prev.add_css_class("flat");
    let tx = cmd_tx.clone();
    bar_prev.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::Previous);
    });
    let bar_play = gtk4::Button::from_icon_name("media-playback-start-symbolic");
    bar_play.add_css_class("notava-play-btn");
    let tx = cmd_tx.clone();
    bar_play.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::TogglePause);
    });
    let bar_next = gtk4::Button::from_icon_name("media-skip-forward-symbolic");
    bar_next.add_css_class("flat");
    let tx = cmd_tx.clone();
    bar_next.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::Next);
    });
    let bar_repeat = gtk4::Button::from_icon_name("media-playlist-repeat-symbolic");
    bar_repeat.add_css_class("flat");
    let tx = cmd_tx.clone();
    bar_repeat.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::CycleRepeat);
    });
    let bar_spinner = gtk4::Spinner::new();
    bar_spinner.set_visible(false);

    bar_btns.append(&bar_shuffle);
    bar_btns.append(&bar_prev);
    bar_btns.append(&bar_play);
    bar_btns.append(&bar_next);
    bar_btns.append(&bar_repeat);
    bar_btns.append(&bar_spinner);
    center_col.append(&bar_btns);

    let bar_seek_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let bar_elapsed = gtk4::Label::new(Some("0:00"));
    bar_elapsed.add_css_class("notava-time-label");
    let bar_seek = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 0.5);
    bar_seek.set_draw_value(false);
    bar_seek.set_hexpand(true);
    let bar_seeking = Rc::new(Cell::new(false));
    let bar_sk_click = gtk4::GestureClick::new();
    let f = bar_seeking.clone();
    bar_sk_click.connect_pressed(move |_, _, _, _| f.set(true));
    let f = bar_seeking.clone();
    let sc_c = bar_seek.clone();
    let tx = cmd_tx.clone();
    bar_sk_click.connect_released(move |_, _, _, _| {
        f.set(false);
        let _ = tx.send_blocking(UiCommand::SeekAbsolute(sc_c.value()));
    });
    bar_seek.add_controller(bar_sk_click);
    let bar_dur = gtk4::Label::new(Some("0:00"));
    bar_dur.add_css_class("notava-time-label");
    bar_seek_row.append(&bar_elapsed);
    bar_seek_row.append(&bar_seek);
    bar_seek_row.append(&bar_dur);
    center_col.append(&bar_seek_row);

    // Right quick-action buttons
    let bar_right = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    bar_right.set_valign(gtk4::Align::Center);
    let btn_lyrics = gtk4::Button::from_icon_name("format-justify-left-symbolic");
    btn_lyrics.add_css_class("flat");
    btn_lyrics.set_tooltip_text(Some(s.tab_lyrics));
    let btn_related = gtk4::Button::from_icon_name("find-location-symbolic");
    btn_related.add_css_class("flat");
    btn_related.set_tooltip_text(Some(s.you_might_also_like));
    let btn_queue = gtk4::Button::from_icon_name("view-list-symbolic");
    btn_queue.add_css_class("flat");
    btn_queue.set_tooltip_text(Some(s.tab_queue));
    let btn_mini = gtk4::Button::from_icon_name("view-restore-symbolic");
    btn_mini.add_css_class("flat");
    btn_mini.set_tooltip_text(Some(s.mini_player));
    let tx = cmd_tx.clone();
    btn_mini.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::ToggleMiniWindow);
    });

    bar_right.append(&btn_lyrics);
    bar_right.append(&btn_related);
    bar_right.append(&btn_queue);
    bar_right.append(&btn_mini);

    bar.append(&bar_track_btn);
    bar.append(&center_col);
    bar.append(&bar_right);
    shell_col.append(&bar);

    root_overlay.set_child(Some(&shell_col));

    // Full-screen blurred player overlay
    let ov_root_slot: Rc<RefCell<Option<gtk4::Overlay>>> = Rc::new(RefCell::new(None));
    let ov_slot_c = ov_root_slot.clone();
    let player_overlay = PlayerOverlay::new(
        cmd_tx.clone(),
        move || {
            if let Some(ref ov_root) = *ov_slot_c.borrow() {
                ov_root.set_visible(false);
            }
        },
        initial_lang,
    );
    *ov_root_slot.borrow_mut() = Some(player_overlay.root.clone());
    root_overlay.add_overlay(&player_overlay.root);

    // Compact Mini Window
    let mini_window = MiniWindow::new(app, cmd_tx.clone(), initial_lang);

    // Wire overlay open buttons
    let ov = player_overlay.clone();
    let tx = cmd_tx.clone();
    bar_track_btn.connect_clicked(move |_| ov.show(PlayerPane::Related, &tx));
    let ov = player_overlay.clone();
    let tx = cmd_tx.clone();
    btn_lyrics.connect_clicked(move |_| ov.show(PlayerPane::Lyrics, &tx));
    let ov = player_overlay.clone();
    let tx = cmd_tx.clone();
    btn_related.connect_clicked(move |_| ov.show(PlayerPane::Related, &tx));
    let ov = player_overlay.clone();
    let tx = cmd_tx.clone();
    btn_queue.connect_clicked(move |_| ov.show(PlayerPane::Queue, &tx));

    // Wire sidebar navigation
    let st_c = stack.clone();
    let prev_c = prev_page_name.clone();
    let pt_c = page_title.clone();
    let sp_c = search_page.clone();
    let lc = lang_cell.clone();
    nav_list.connect_row_selected(move |_, row| {
        let Some(row) = row else {
            return;
        };
        let st = strings(lc.get());
        match row.index() {
            0 => {
                *prev_c.borrow_mut() = "home".into();
                st_c.set_visible_child_name("home");
                pt_c.set_text(st.nav_home);
            }
            1 => {
                *prev_c.borrow_mut() = "search".into();
                st_c.set_visible_child_name("search");
                pt_c.set_text(st.nav_search);
                sp_c.focus();
            }
            4 => {
                *prev_c.borrow_mut() = "settings".into();
                st_c.set_visible_child_name("settings");
                pt_c.set_text(st.nav_settings);
            }
            _ => {}
        }
    });

    // Global keyboard shortcuts
    let key_ctrl = gtk4::EventControllerKey::new();
    let tx = cmd_tx.clone();
    let ov = player_overlay.clone();
    let win_for_key = window.clone();
    let nav_for_key = nav_list.clone();
    let row_search_c = row_search.clone();
    let sp_for_key = search_page.clone();
    let backend_for_vol = backend.clone();
    key_ctrl.connect_key_pressed(move |_, key, _code, mods| {
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let focus_is_text = gtk4::prelude::GtkWindowExt::focus(&win_for_key)
            .map(|w| w.is::<gtk4::Text>() || w.is::<gtk4::SearchEntry>() || w.is::<gtk4::Entry>())
            .unwrap_or(false);

        if key == gdk::Key::Escape && ov.is_visible() {
            ov.hide();
            return glib::Propagation::Stop;
        }
        if ctrl && key == gdk::Key::f {
            nav_for_key.select_row(Some(&row_search_c));
            sp_for_key.focus();
            return glib::Propagation::Stop;
        }
        if ctrl && key == gdk::Key::l {
            ov.show(PlayerPane::Lyrics, &tx);
            return glib::Propagation::Stop;
        }
        if ctrl && key == gdk::Key::r {
            ov.show(PlayerPane::Related, &tx);
            return glib::Propagation::Stop;
        }
        if ctrl && key == gdk::Key::m {
            let _ = tx.send_blocking(UiCommand::ToggleMiniWindow);
            return glib::Propagation::Stop;
        }
        if !focus_is_text {
            match key {
                gdk::Key::space => {
                    let _ = tx.send_blocking(UiCommand::TogglePause);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Left if shift => {
                    let _ = tx.send_blocking(UiCommand::Previous);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Right if shift => {
                    let _ = tx.send_blocking(UiCommand::Next);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Left => {
                    let _ = tx.send_blocking(UiCommand::SeekRelative(-5.0));
                    return glib::Propagation::Stop;
                }
                gdk::Key::Right => {
                    let _ = tx.send_blocking(UiCommand::SeekRelative(5.0));
                    return glib::Propagation::Stop;
                }
                gdk::Key::Up => {
                    let vol = backend_for_vol.mpv.snapshot().volume + 5.0;
                    let _ = tx.send_blocking(UiCommand::SetVolume(vol));
                    return glib::Propagation::Stop;
                }
                gdk::Key::Down => {
                    let vol = backend_for_vol.mpv.snapshot().volume - 5.0;
                    let _ = tx.send_blocking(UiCommand::SetVolume(vol));
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    // Close-to-tray behavior
    let minimize_flag = Rc::new(Cell::new(backend.minimize_to_tray()));
    let min_c = minimize_flag.clone();
    let backend_close = backend.clone();
    let win_close = window.clone();
    let quitting = Rc::new(Cell::new(false));
    let quit_flag = quitting.clone();
    let tx_close = cmd_tx.clone();
    window.connect_close_request(move |_| {
        if !quit_flag.get() && min_c.get() && backend_close.tray.is_active() {
            win_close.set_visible(false);
            let title = backend_close
                .queue
                .lock()
                .ok()
                .and_then(|q| {
                    q.current_track()
                        .map(|t| format!("{} — {}", t.title, t.artist))
                })
                .unwrap_or_else(|| "Notava".into());
            backend_close.tray.update_state(
                &backend_close.rt,
                backend_close.mpv.snapshot().playing,
                false,
                title,
            );
            glib::Propagation::Stop
        } else {
            let _ = tx_close.send_blocking(UiCommand::Quit);
            glib::Propagation::Proceed
        }
    });

    // Main GTK4 UI event loop consuming UiEvent from backend
    window.set_content(Some(&toast_overlay));
    let app_c = app.clone();
    let win_c = window.clone();
    let mini_c = mini_window.clone();
    let ov_c = player_overlay.clone();
    let home_c = home_page.clone();
    let search_c = search_page.clone();
    let detail_c = detail_page.clone();
    let settings_c = settings_page.clone();
    let stack_c = stack.clone();
    let tx_c = cmd_tx.clone();
    let b_c = backend.clone();
    let toast_c = toast_overlay.clone();
    let last_snap = Rc::new(RefCell::new(PlaybackSnapshot::default()));
    let bar_art_c = bar_art.clone();
    let bar_title_c = bar_title.clone();
    let bar_artist_c = bar_artist.clone();
    let bar_play_c = bar_play.clone();
    let bar_shuffle_c = bar_shuffle.clone();
    let bar_repeat_c = bar_repeat.clone();
    let bar_spinner_c = bar_spinner.clone();
    let bar_seek_c = bar_seek.clone();
    let bar_elapsed_c = bar_elapsed.clone();
    let bar_dur_c = bar_dur.clone();
    let bar_seeking_c = bar_seeking.clone();
    let ytdlp_banner_c = ytdlp_banner.clone();
    let ytdlp_lbl_c = ytdlp_banner_lbl.clone();
    let update_banner_c = update_banner.clone();
    let avail_update_c = available_update.clone();

    glib::spawn_future_local(async move {
        while let Ok(ev) = event_rx.recv().await {
            let cur_lang = lang_cell.get();
            let st = strings(cur_lang);
            match ev {
                UiEvent::HomeLoading => home_c.set_loading(cur_lang),
                UiEvent::HomeLoaded {
                    feed,
                    active_params,
                } => {
                    home_c.render_feed(
                        &feed,
                        &b_c.rt,
                        &b_c.artwork,
                        &tx_c,
                        cur_lang,
                        active_params.as_deref(),
                    );
                }
                UiEvent::HomeFailed(err) => {
                    tracing::warn!("Home load error: {err}");
                    home_c.set_error(cur_lang);
                }
                UiEvent::SearchLoading => search_c.set_loading(),
                UiEvent::SearchLoaded {
                    query,
                    filter,
                    hits,
                } => {
                    tracing::debug!("Search '{query}' ({filter:?}) returned {} hits", hits.len());
                    search_c.render_hits(&hits, &b_c.rt, &b_c.artwork, &tx_c, cur_lang);
                }
                UiEvent::SearchFailed(err) => {
                    tracing::warn!("Search error: {err}");
                    search_c.set_error(cur_lang);
                }
                UiEvent::SuggestionsLoaded(sug) => search_c.render_suggestions(&sug, &tx_c),
                UiEvent::DetailLoading => {
                    ov_c.hide();
                    stack_c.set_visible_child_name("detail");
                    detail_c.set_loading();
                }
                UiEvent::AlbumOrPlaylistLoaded(page) => {
                    detail_c.render_album_or_playlist(
                        &page,
                        &b_c.rt,
                        &b_c.artwork,
                        &tx_c,
                        cur_lang,
                    );
                }
                UiEvent::ArtistLoaded(page) => {
                    detail_c.render_artist(&page, &b_c.rt, &b_c.artwork, &tx_c, cur_lang);
                }
                UiEvent::DetailFailed(err) => detail_c.set_error(&err),
                UiEvent::TrackChanged {
                    song,
                    queue,
                    current_index,
                } => {
                    if let Some(ref track) = song {
                        bar_title_c.set_text(&track.title);
                        bar_artist_c.set_text(&track.artist);
                        load_picture(
                            &b_c.rt,
                            &b_c.artwork,
                            &bar_art_c,
                            track.thumbnail_url.clone(),
                        );
                    } else {
                        bar_title_c.set_text(st.nothing_playing);
                        bar_artist_c.set_text(st.pick_a_track);
                        load_picture(&b_c.rt, &b_c.artwork, &bar_art_c, None);
                    }
                    ov_c.update_track(song.as_ref(), &b_c.rt, &b_c.artwork, &tx_c, cur_lang);
                    ov_c.render_queue(
                        &queue,
                        current_index,
                        &b_c.rt,
                        &b_c.artwork,
                        &tx_c,
                        cur_lang,
                    );
                    mini_c.update_track(song.as_ref(), &b_c.rt, &b_c.artwork, cur_lang);
                }
                UiEvent::QueueUpdated {
                    queue,
                    current_index,
                    shuffle,
                    repeat,
                } => {
                    ov_c.render_queue(
                        &queue,
                        current_index,
                        &b_c.rt,
                        &b_c.artwork,
                        &tx_c,
                        cur_lang,
                    );
                    ov_c.update_modes(shuffle, repeat);
                    if shuffle {
                        bar_shuffle_c.add_css_class("notava-icon-active");
                    } else {
                        bar_shuffle_c.remove_css_class("notava-icon-active");
                    }
                    match repeat {
                        RepeatMode::Off => {
                            bar_repeat_c.set_icon_name("media-playlist-repeat-symbolic");
                            bar_repeat_c.remove_css_class("notava-icon-active");
                        }
                        RepeatMode::All => {
                            bar_repeat_c.set_icon_name("media-playlist-repeat-symbolic");
                            bar_repeat_c.add_css_class("notava-icon-active");
                        }
                        RepeatMode::One => {
                            bar_repeat_c.set_icon_name("media-playlist-repeat-song-symbolic");
                            bar_repeat_c.add_css_class("notava-icon-active");
                        }
                    }
                }
                UiEvent::PlaybackUpdated(snap) => {
                    *last_snap.borrow_mut() = snap.clone();
                    bar_play_c.set_icon_name(if snap.playing {
                        "media-playback-pause-symbolic"
                    } else {
                        "media-playback-start-symbolic"
                    });
                    if !bar_seeking_c.get() {
                        let max = snap.duration_secs.max(1.0);
                        bar_seek_c.set_range(0.0, max);
                        bar_seek_c.set_value(snap.position_secs.clamp(0.0, max));
                        bar_elapsed_c.set_text(&format_time(snap.position_secs));
                        bar_dur_c.set_text(&format_time(snap.duration_secs));
                    }
                    ov_c.update_snapshot(&snap);
                    mini_c.update_snapshot(&snap);
                }
                UiEvent::StreamLoading(loading) => {
                    bar_spinner_c.set_visible(loading);
                    if loading {
                        bar_spinner_c.start();
                    } else {
                        bar_spinner_c.stop();
                    }
                }
                UiEvent::StreamError(msg) => {
                    toast_c.add_toast(adw::Toast::new(&msg));
                }
                UiEvent::YtDlpStatus(status) => {
                    ytdlp_banner_c.set_visible(status.is_err());
                    settings_c.set_ytdlp_status(status, cur_lang);
                }
                UiEvent::UpdateChecking => {
                    settings_c.set_update_checking(cur_lang);
                }
                UiEvent::UpdateAvailable(info) => {
                    update_banner_c
                        .set_title(&format!("{} v{}", st.update_available_prefix, info.version));
                    update_banner_c.set_button_label(Some(st.update_btn));
                    update_banner_c.set_revealed(true);
                    *avail_update_c.borrow_mut() = Some(info.clone());
                    settings_c.set_update_available(info, cur_lang);
                }
                UiEvent::UpdateUpToDate { manual } => {
                    update_banner_c.set_revealed(false);
                    *avail_update_c.borrow_mut() = None;
                    settings_c.set_update_up_to_date(cur_lang);
                    if manual {
                        toast_c.add_toast(adw::Toast::new(st.update_up_to_date));
                    }
                }
                UiEvent::UpdateProgress(msg) => {
                    settings_c.set_update_busy(&msg);
                    toast_c.add_toast(adw::Toast::new(&msg));
                }
                UiEvent::UpdateInstalled(version) => {
                    update_banner_c.set_revealed(false);
                    settings_c.set_update_idle(
                        &format!("v{version} — {}", st.update_ready_title),
                        cur_lang,
                    );
                    show_update_ready_dialog(&win_c, &version, &tx_c, cur_lang);
                }
                UiEvent::UpdateFailed {
                    message,
                    fallback_cmd,
                    release_url,
                } => {
                    settings_c.set_update_idle(
                        &format!("{} {message}", st.update_failed_prefix),
                        cur_lang,
                    );
                    show_update_failed_dialog(
                        &win_c,
                        &toast_c,
                        &message,
                        fallback_cmd.as_deref(),
                        &release_url,
                        cur_lang,
                    );
                }
                UiEvent::RelatedLoading(vid) => ov_c.set_related_loading(&vid, cur_lang),
                UiEvent::RelatedLoaded { video_id, songs } => {
                    ov_c.render_related(&video_id, &songs, &b_c.rt, &b_c.artwork, &tx_c, cur_lang);
                }
                UiEvent::RelatedFailed { video_id, error } => {
                    tracing::warn!("Related tracks error for {video_id}: {error}");
                    ov_c.set_related_error(&video_id, cur_lang, &tx_c);
                }
                UiEvent::LyricsLoading(vid) => ov_c.set_lyrics_loading(&vid, cur_lang),
                UiEvent::LyricsLoaded { video_id, lyrics } => {
                    ov_c.render_lyrics(&video_id, lyrics, &tx_c, cur_lang);
                }
                UiEvent::Toast(msg) => {
                    toast_c.add_toast(adw::Toast::new(&msg));
                }
                UiEvent::LanguageChanged(new_lang) => {
                    lang_cell.set(new_lang);
                    let ns = strings(new_lang);
                    lbl_home.set_text(ns.nav_home);
                    lbl_search.set_text(ns.nav_search);
                    lbl_lib.set_text(ns.nav_library_soon);
                    lbl_dj.set_text(ns.nav_ai_dj_soon);
                    lbl_settings.set_text(ns.nav_settings);
                    ytdlp_lbl_c.set_text(ns.ytdlp_missing_banner);
                    update_banner_c.set_button_label(Some(ns.update_btn));
                    if let Some(ref info) = *avail_update_c.borrow() {
                        update_banner_c.set_title(&format!(
                            "{} v{}",
                            ns.update_available_prefix, info.version
                        ));
                    }
                    search_c.update_lang(new_lang);
                    detail_c.update_lang(new_lang);
                    settings_c.update_lang(new_lang);
                    ov_c.update_lang(new_lang);
                }
                UiEvent::MinimizeToTrayChanged(enabled) => {
                    minimize_flag.set(enabled);
                }
                UiEvent::ToggleMiniWindow => mini_c.toggle(),
                UiEvent::ToggleMainWindow => {
                    let next = !win_c.is_visible();
                    win_c.set_visible(next);
                    if next {
                        win_c.present();
                    }
                    b_c.tray.update_state(
                        &b_c.rt,
                        last_snap.borrow().playing,
                        next,
                        "Notava".into(),
                    );
                }
                UiEvent::ShowMainWindow => {
                    win_c.set_visible(true);
                    win_c.present();
                    b_c.tray.update_state(
                        &b_c.rt,
                        last_snap.borrow().playing,
                        true,
                        "Notava".into(),
                    );
                }
                UiEvent::Quit => {
                    quitting.set(true);
                    mini_c.window.set_visible(false);
                    app_c.quit();
                    break;
                }
            }
        }
    });

    // Kick off initial YouTube Music home load + yt-dlp diagnostic check + update check
    let _ = cmd_tx.send_blocking(UiCommand::LoadHome { params: None });
    let _ = cmd_tx.send_blocking(UiCommand::CheckYtDlp);
    let _ = cmd_tx.send_blocking(UiCommand::CheckForUpdates { manual: false });

    window
}

fn show_update_dialog(
    win: &adw::ApplicationWindow,
    info: &UpdateInfo,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let notes_preview = if info.notes.trim().is_empty() {
        String::new()
    } else {
        let trimmed = info.notes.trim();
        let body: String = trimmed.chars().take(1200).collect();
        if trimmed.chars().count() > 1200 {
            format!("\n\n{body}…")
        } else {
            format!("\n\n{body}")
        }
    };
    let heading = format!("{} — v{}", s.update_dialog_title, info.version);
    let body = format!(
        "{} v{}{}",
        s.update_available_prefix, info.version, notes_preview
    );
    let dialog = adw::AlertDialog::builder()
        .heading(&heading)
        .body(&body)
        .build();
    dialog.add_response("later", s.update_later);
    dialog.add_response("open", s.update_open_release);
    if info.asset_url.is_some() {
        dialog.add_response("update", s.update_btn);
        dialog.set_response_appearance("update", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("update"));
    } else {
        dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("open"));
    }
    dialog.set_close_response("later");

    let info_c = info.clone();
    let tx_c = cmd_tx.clone();
    let win_c = win.clone();
    dialog.connect_response(None, move |_, resp| match resp {
        "update" => {
            let _ = tx_c.send_blocking(UiCommand::InstallUpdate(info_c.clone()));
        }
        "open" => {
            gtk4::UriLauncher::new(&info_c.release_url).launch(
                Some(&win_c),
                gtk4::gio::Cancellable::NONE,
                |_| {},
            );
        }
        _ => {}
    });
    dialog.present(Some(win));
}

fn show_update_ready_dialog(
    win: &adw::ApplicationWindow,
    version: &str,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let dialog = adw::AlertDialog::builder()
        .heading(format!("{} (v{version})", s.update_ready_title))
        .body(s.update_ready_body)
        .build();
    dialog.add_response("later", s.update_later);
    dialog.add_response("restart", s.update_restart_now);
    dialog.set_response_appearance("restart", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("restart"));
    dialog.set_close_response("later");

    let tx_c = cmd_tx.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "restart" {
            let _ = tx_c.send_blocking(UiCommand::RestartApp);
        }
    });
    dialog.present(Some(win));
}

fn show_update_failed_dialog(
    win: &adw::ApplicationWindow,
    toast_overlay: &adw::ToastOverlay,
    message: &str,
    fallback_cmd: Option<&str>,
    release_url: &str,
    lang: Lang,
) {
    let s = strings(lang);
    let body = match fallback_cmd {
        Some(cmd) => format!("{message}\n\n{}\n{cmd}", s.update_manual_hint),
        None => message.to_string(),
    };
    let dialog = adw::AlertDialog::builder()
        .heading(s.update_failed_prefix)
        .body(&body)
        .build();
    dialog.add_response("ok", "OK");
    dialog.add_response("open", s.update_open_release);
    if fallback_cmd.is_some() {
        dialog.add_response("copy", s.update_copy_cmd);
        dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    }
    dialog.set_close_response("ok");

    let win_c = win.clone();
    let toast_c = toast_overlay.clone();
    let cmd_owned = fallback_cmd.map(str::to_string);
    let url_owned = release_url.to_string();
    let copied_msg = s.update_copied_toast.to_string();
    dialog.connect_response(None, move |_, resp| match resp {
        "copy" => {
            if let Some(ref cmd) = cmd_owned {
                win_c.clipboard().set_text(cmd);
                toast_c.add_toast(adw::Toast::new(&copied_msg));
            }
        }
        "open" => {
            gtk4::UriLauncher::new(&url_owned).launch(
                Some(&win_c),
                gtk4::gio::Cancellable::NONE,
                |_| {},
            );
        }
        _ => {}
    });
    dialog.present(Some(win));
}

fn make_nav_row(
    icon_name: &str,
    label: &str,
    badge: Option<&str>,
) -> (gtk4::ListBoxRow, gtk4::Label) {
    let row = gtk4::ListBoxRow::new();
    row.add_css_class("notava-nav-row");
    let h = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let icon = gtk4::Image::from_icon_name(icon_name);
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_halign(gtk4::Align::Start);
    lbl.set_hexpand(true);
    h.append(&icon);
    h.append(&lbl);
    if let Some(b) = badge {
        let pill = gtk4::Label::new(Some(b));
        pill.add_css_class("notava-phase-pill");
        h.append(&pill);
    }
    row.set_child(Some(&h));
    (row, lbl)
}
