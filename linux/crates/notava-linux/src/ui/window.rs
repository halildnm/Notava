use crate::app::{AppBackend, UiCommand, UiEvent};
use crate::ui::helpers::{format_time, load_picture};
use crate::ui::mini_window::MiniWindow;
use crate::ui::pages::ai_dj::AiDjPage;
use crate::ui::pages::detail::DetailPage;
use crate::ui::pages::equalizer::EqualizerPage;
use crate::ui::pages::explore::ExplorePage;
use crate::ui::pages::home::HomePage;
use crate::ui::pages::library::LibraryPage;
use crate::ui::pages::listen_together::ListenTogetherPage;
use crate::ui::pages::replay::ReplayPage;
use crate::ui::pages::search::SearchPage;
use crate::ui::pages::settings::SettingsPage;
use crate::ui::player_overlay::{PlayerOverlay, PlayerPane};
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_audio::RepeatMode;
use notava_core::{strings, Lang, Song, ThemeMode, UpdateInfo};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone)]
enum DetailEntry {
    AlbumOrPlaylist(String),
    Artist(String),
}

fn apply_theme(window: &adw::ApplicationWindow, mini: &adw::Window, mode: ThemeMode) {
    let style = adw::StyleManager::default();
    let is_dark = match mode {
        ThemeMode::Dark => {
            style.set_color_scheme(adw::ColorScheme::ForceDark);
            true
        }
        ThemeMode::Light => {
            style.set_color_scheme(adw::ColorScheme::ForceLight);
            false
        }
        ThemeMode::System => {
            style.set_color_scheme(adw::ColorScheme::Default);
            style.is_dark()
        }
    };
    for w in [
        window.upcast_ref::<gtk4::Widget>(),
        mini.upcast_ref::<gtk4::Widget>(),
    ] {
        if is_dark {
            w.add_css_class("notava-theme-dark");
            w.remove_css_class("notava-theme-light");
        } else {
            w.add_css_class("notava-theme-light");
            w.remove_css_class("notava-theme-dark");
        }
    }
}

pub fn build_main_window(
    app: &adw::Application,
    backend: Arc<AppBackend>,
    cmd_tx: async_channel::Sender<UiCommand>,
    event_rx: async_channel::Receiver<UiEvent>,
) -> adw::ApplicationWindow {
    let initial_lang = backend.current_lang();
    let initial_theme = backend.theme_mode();
    let lang_cell = Rc::new(Cell::new(initial_lang));
    let s = strings(initial_lang);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(s.app_name)
        .default_width(1260)
        .default_height(800)
        .build();
    window.set_size_request(720, 520);
    window.add_css_class("notava-shell");

    let mini = MiniWindow::new(app, cmd_tx.clone(), initial_lang);
    apply_theme(&window, &mini.window, initial_theme);

    let root_overlay = gtk4::Overlay::new();
    let shell_col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    shell_col.set_vexpand(true);
    shell_col.set_hexpand(true);

    // Fix High #14: ToastOverlay wraps ONLY the content split view, never covering the bottom player dock!
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_vexpand(true);
    toast_overlay.set_hexpand(true);

    let split_view = adw::OverlaySplitView::new();
    split_view.set_min_sidebar_width(214.0);
    split_view.set_max_sidebar_width(248.0);
    split_view.set_vexpand(true);
    toast_overlay.set_child(Some(&split_view));

    // Fix Medium #36: responsive breakpoint collapses sidebar on narrow windows (<860sp)
    let bp = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 860sp").unwrap());
    bp.add_setter(&split_view, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(bp);

    // --- Sidebar ---
    let sidebar_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    sidebar_box.add_css_class("notava-sidebar");

    let brand_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    brand_row.set_margin_start(16);
    brand_row.set_margin_end(16);
    brand_row.set_margin_top(16);
    brand_row.set_margin_bottom(12);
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
    nav_list.set_vexpand(true);

    let (row_home, lbl_home) = make_nav_row("notava-home-symbolic", s.nav_home);
    let (row_explore, lbl_explore) = make_nav_row("notava-explore-symbolic", s.nav_explore);
    let (row_search, lbl_search) = make_nav_row("notava-search-symbolic", s.nav_search);
    let (row_lib, lbl_lib) = make_nav_row("notava-library-symbolic", s.nav_library);
    let (row_replay, lbl_replay) = make_nav_row("notava-replay-symbolic", s.nav_replay);
    let (row_dj, lbl_dj) = make_nav_row("notava-ai-symbolic", s.nav_ai_dj);
    let (row_eq, lbl_eq) = make_nav_row("notava-eq-symbolic", s.nav_equalizer);
    let (row_jam, lbl_jam) = make_nav_row("notava-jam-symbolic", s.nav_listen_together);
    let (row_settings, lbl_settings) = make_nav_row("notava-settings-symbolic", s.nav_settings);

    for r in [
        &row_home,
        &row_explore,
        &row_search,
        &row_lib,
        &row_replay,
        &row_dj,
        &row_eq,
        &row_jam,
        &row_settings,
    ] {
        nav_list.append(r);
    }
    nav_list.select_row(Some(&row_home));
    sidebar_box.append(&nav_list);

    // Compact account chip at bottom of sidebar
    let acct_btn = gtk4::Button::new();
    acct_btn.add_css_class("flat");
    acct_btn.set_margin_start(10);
    acct_btn.set_margin_end(10);
    acct_btn.set_margin_bottom(10);
    let acct_row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let acct_icon = gtk4::Image::from_icon_name("notava-account-symbolic");
    let signed_in_cell = Rc::new(Cell::new(backend.repo.client().is_signed_in()));
    let acct_lbl = gtk4::Label::new(Some(if signed_in_cell.get() {
        "YouTube Music"
    } else {
        s.sidebar_sign_in
    }));
    acct_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    acct_lbl.add_css_class("notava-card-sub");
    acct_row_box.append(&acct_icon);
    acct_row_box.append(&acct_lbl);
    acct_btn.set_child(Some(&acct_row_box));
    sidebar_box.append(&acct_btn);

    split_view.set_sidebar(Some(&sidebar_box));

    // --- Content area ---
    let content_col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let header = adw::HeaderBar::new();
    let toggle_sidebar_btn = gtk4::ToggleButton::new();
    toggle_sidebar_btn.set_icon_name("notava-sidebar-symbolic");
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
    stack.set_transition_duration(160);
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    let home_page = HomePage::new(cmd_tx.clone(), initial_lang);
    let explore_page = ExplorePage::new(initial_lang);
    let search_page = SearchPage::new(cmd_tx.clone(), initial_lang);
    search_page.set_recent_searches(backend.db.recent_searches(12), initial_lang);
    let library_page = LibraryPage::new(cmd_tx.clone(), initial_lang);
    library_page.bind_tab_clicks(
        backend.rt.clone(),
        backend.artwork.clone(),
        cmd_tx.clone(),
        lang_cell.clone(),
    );
    let replay_page = ReplayPage::new(initial_lang);
    let ai_dj_page = AiDjPage::new(cmd_tx.clone(), initial_lang);
    let eq_page = EqualizerPage::new(cmd_tx.clone(), initial_lang);
    let jam_page = ListenTogetherPage::new(cmd_tx.clone(), initial_lang);

    // Multi-level detail navigation stack (Fix Medium #35)
    let prev_page_name = Rc::new(RefCell::new("home".to_string()));
    let detail_stack: Rc<RefCell<Vec<DetailEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let detail_page = {
        let ds = detail_stack.clone();
        let st = stack.clone();
        let prev = prev_page_name.clone();
        let tx = cmd_tx.clone();
        let pt = page_title.clone();
        let lc = lang_cell.clone();
        DetailPage::new(
            move || {
                let mut v = ds.borrow_mut();
                if !v.is_empty() {
                    v.pop();
                }
                if let Some(entry) = v.last().cloned() {
                    match entry {
                        DetailEntry::AlbumOrPlaylist(id) => {
                            let _ = tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(id));
                        }
                        DetailEntry::Artist(id) => {
                            let _ = tx.send_blocking(UiCommand::OpenArtist(id));
                        }
                    }
                } else {
                    let target = prev.borrow().clone();
                    st.set_visible_child_name(&target);
                    pt.set_text(title_for_page(&target, lc.get()));
                }
            },
            initial_lang,
        )
    };

    let lang_setting = backend
        .db
        .get_setting("language")
        .unwrap_or_else(|| "auto".to_string());
    let win_for_sc = window.clone();
    let lc_for_sc = lang_cell.clone();
    let settings_page = SettingsPage::new(
        cmd_tx.clone(),
        initial_lang,
        &lang_setting,
        initial_theme,
        backend.reduce_animations(),
        backend.minimize_to_tray(),
        backend.notifications_enabled(),
        backend.db.get_bool("discord_rpc", false),
        &backend
            .db
            .get_setting("listenbrainz_token")
            .unwrap_or_default(),
        &backend.ai_config(),
        move || show_shortcuts_dialog(&win_for_sc, lc_for_sc.get()),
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
    stack.add_named(&explore_page.root, Some("explore"));
    stack.add_named(&search_page.root, Some("search"));
    stack.add_named(&library_page.root, Some("library"));
    stack.add_named(&replay_page.root, Some("replay"));
    stack.add_named(&ai_dj_page.root, Some("ai_dj"));
    stack.add_named(&eq_page.root, Some("equalizer"));
    stack.add_named(&jam_page.root, Some("jam"));
    stack.add_named(&detail_page.root, Some("detail"));
    stack.add_named(&settings_page.root, Some("settings"));
    stack.set_visible_child_name("home");
    content_col.append(&stack);

    split_view.set_content(Some(&content_col));
    shell_col.append(&toast_overlay);

    // --- Floating Frosted Glass Bottom Player Dock ---
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
    bar.add_css_class("notava-bottom-dock");
    bar.set_size_request(-1, 68);

    let bar_track_btn = gtk4::Button::new();
    bar_track_btn.add_css_class("flat");
    bar_track_btn.set_tooltip_text(Some(s.expand_player));
    let bar_track_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    bar_track_box.set_size_request(250, -1);
    let bar_art = gtk4::Picture::new();
    bar_art.set_content_fit(gtk4::ContentFit::Cover);
    bar_art.set_can_shrink(true);
    bar_art.set_size_request(48, 48);
    bar_art.add_css_class("notava-art-mini");
    bar_art.set_overflow(gtk4::Overflow::Hidden);
    let bar_meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    bar_meta.set_valign(gtk4::Align::Center);
    let bar_title = gtk4::Label::new(Some(s.nothing_playing));
    bar_title.add_css_class("notava-track-title");
    bar_title.set_halign(gtk4::Align::Start);
    bar_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    bar_title.set_max_width_chars(22);
    let bar_artist = gtk4::Label::new(Some(s.pick_a_track));
    bar_artist.add_css_class("notava-track-sub");
    bar_artist.set_halign(gtk4::Align::Start);
    bar_artist.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    bar_artist.set_max_width_chars(24);
    bar_meta.append(&bar_title);
    bar_meta.append(&bar_artist);
    bar_track_box.append(&bar_art);
    bar_track_box.append(&bar_meta);
    bar_track_btn.set_child(Some(&bar_track_box));

    let bar_like = gtk4::Button::from_icon_name("notava-heart-symbolic");
    bar_like.add_css_class("flat");
    bar_like.set_valign(gtk4::Align::Center);
    let current_song_rc: Rc<RefCell<Option<Song>>> = Rc::new(RefCell::new(None));
    {
        let cs = current_song_rc.clone();
        let tx = cmd_tx.clone();
        bar_like.connect_clicked(move |_| {
            if let Some(song) = cs.borrow().clone() {
                let _ = tx.send_blocking(UiCommand::ToggleLike(song));
            }
        });
    }

    // Center transport & seek
    let center_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    center_col.set_hexpand(true);
    center_col.set_valign(gtk4::Align::Center);

    let bar_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    bar_btns.set_halign(gtk4::Align::Center);
    bar_btns.set_valign(gtk4::Align::Center);
    let bar_shuffle = gtk4::Button::from_icon_name("notava-shuffle-symbolic");
    bar_shuffle.add_css_class("flat");
    bar_shuffle.set_valign(gtk4::Align::Center);
    {
        let tx = cmd_tx.clone();
        bar_shuffle.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::ToggleShuffle);
        });
    }
    let bar_prev = gtk4::Button::from_icon_name("notava-prev-symbolic");
    bar_prev.add_css_class("flat");
    bar_prev.set_valign(gtk4::Align::Center);
    {
        let tx = cmd_tx.clone();
        bar_prev.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::Previous);
        });
    }
    let bar_play = gtk4::Button::from_icon_name("notava-play-symbolic");
    bar_play.add_css_class("notava-play-btn");
    bar_play.set_valign(gtk4::Align::Center);
    {
        let tx = cmd_tx.clone();
        bar_play.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::TogglePause);
        });
    }
    let bar_next = gtk4::Button::from_icon_name("notava-next-symbolic");
    bar_next.add_css_class("flat");
    bar_next.set_valign(gtk4::Align::Center);
    {
        let tx = cmd_tx.clone();
        bar_next.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::Next);
        });
    }
    let bar_repeat = gtk4::Button::from_icon_name("notava-repeat-symbolic");
    bar_repeat.add_css_class("flat");
    bar_repeat.set_valign(gtk4::Align::Center);
    {
        let tx = cmd_tx.clone();
        bar_repeat.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::CycleRepeat);
        });
    }
    bar_btns.append(&bar_shuffle);
    bar_btns.append(&bar_prev);
    bar_btns.append(&bar_play);
    bar_btns.append(&bar_next);
    bar_btns.append(&bar_repeat);

    let bar_seek_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let bar_elapsed = gtk4::Label::new(Some("0:00"));
    bar_elapsed.add_css_class("notava-time-label");
    let bar_seek = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 0.5);
    bar_seek.set_draw_value(false);
    bar_seek.set_hexpand(true);
    let bar_seeking = Rc::new(Cell::new(false));
    let sk = gtk4::GestureClick::new();
    {
        let sf = bar_seeking.clone();
        sk.connect_pressed(move |_, _, _, _| sf.set(true));
        let sf = bar_seeking.clone();
        sk.connect_cancel(move |_, _| sf.set(false));
        let sf = bar_seeking.clone();
        sk.connect_stopped(move |_| sf.set(false));
        let sf = bar_seeking.clone();
        let sc = bar_seek.clone();
        let tx = cmd_tx.clone();
        sk.connect_released(move |_, _, _, _| {
            sf.set(false);
            let _ = tx.send_blocking(UiCommand::SeekAbsolute(sc.value()));
        });
    }
    bar_seek.add_controller(sk);
    {
        let sf = bar_seeking.clone();
        let tx = cmd_tx.clone();
        bar_seek.connect_change_value(move |_, _, val| {
            if !sf.get() {
                let _ = tx.send_blocking(UiCommand::SeekAbsolute(val));
            }
            glib::Propagation::Proceed
        });
    }
    let bar_duration = gtk4::Label::new(Some("0:00"));
    bar_duration.add_css_class("notava-time-label");
    bar_seek_row.append(&bar_elapsed);
    bar_seek_row.append(&bar_seek);
    bar_seek_row.append(&bar_duration);

    center_col.append(&bar_btns);
    center_col.append(&bar_seek_row);

    // Right actions
    let right_col = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    right_col.set_valign(gtk4::Align::Center);
    let bar_lyrics_btn = gtk4::Button::from_icon_name("notava-lyrics-symbolic");
    bar_lyrics_btn.add_css_class("flat");
    bar_lyrics_btn.set_tooltip_text(Some(s.tab_lyrics));
    let bar_queue_btn = gtk4::Button::from_icon_name("notava-queue-symbolic");
    bar_queue_btn.add_css_class("flat");
    bar_queue_btn.set_tooltip_text(Some(s.tab_queue));
    let bar_mini_btn = gtk4::Button::from_icon_name("notava-mini-symbolic");
    bar_mini_btn.add_css_class("flat");
    bar_mini_btn.set_tooltip_text(Some(s.mini_player));
    {
        let tx = cmd_tx.clone();
        bar_mini_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::ToggleMiniWindow);
        });
    }
    let bar_vol_icon = gtk4::Image::from_icon_name("notava-volume-symbolic");
    let bar_vol = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 1.0);
    bar_vol.set_draw_value(false);
    bar_vol.set_size_request(86, -1);
    bar_vol.set_value(backend.mpv.snapshot().volume);
    let suppress_bar_vol = Rc::new(Cell::new(false));
    {
        let sup = suppress_bar_vol.clone();
        let tx = cmd_tx.clone();
        bar_vol.connect_value_changed(move |sc| {
            if !sup.get() {
                let _ = tx.send_blocking(UiCommand::SetVolume(sc.value()));
            }
        });
    }
    right_col.append(&bar_lyrics_btn);
    right_col.append(&bar_queue_btn);
    right_col.append(&bar_mini_btn);
    right_col.append(&bar_vol_icon);
    right_col.append(&bar_vol);

    bar.append(&bar_track_btn);
    bar.append(&bar_like);
    bar.append(&center_col);
    bar.append(&right_col);
    shell_col.append(&bar);

    root_overlay.set_child(Some(&shell_col));

    let player_overlay_slot: Rc<RefCell<Option<PlayerOverlay>>> = Rc::new(RefCell::new(None));
    let slot_for_close = player_overlay_slot.clone();
    let player_overlay = PlayerOverlay::new(
        cmd_tx.clone(),
        move || {
            if let Some(p) = slot_for_close.borrow().as_ref() {
                p.root.set_visible(false);
            }
        },
        initial_lang,
    );
    player_overlay.set_reduce_animations(backend.reduce_animations());
    *player_overlay_slot.borrow_mut() = Some(player_overlay.clone());
    root_overlay.add_overlay(&player_overlay.root);

    window.set_content(Some(&root_overlay));

    // Wire expand triggers
    {
        let po = player_overlay.clone();
        bar_track_btn.connect_clicked(move |_| po.root.set_visible(true));
    }
    {
        let po = player_overlay.clone();
        bar_lyrics_btn.connect_clicked(move |_| {
            po.root.set_visible(true);
            po.show_pane(PlayerPane::Lyrics);
        });
    }
    {
        let po = player_overlay.clone();
        bar_queue_btn.connect_clicked(move |_| {
            po.root.set_visible(true);
            po.show_pane(PlayerPane::Queue);
        });
    }
    {
        let nl = nav_list.clone();
        let rs = row_settings.clone();
        acct_btn.connect_clicked(move |_| {
            nl.select_row(Some(&rs));
        });
    }

    // Sidebar navigation
    {
        let st = stack.clone();
        let pt = page_title.clone();
        let lc = lang_cell.clone();
        let po = player_overlay.clone();
        let prev = prev_page_name.clone();
        let ds = detail_stack.clone();
        let tx = cmd_tx.clone();
        nav_list.connect_row_selected(move |_, opt_row| {
            let Some(row) = opt_row else {
                return;
            };
            po.root.set_visible(false);
            ds.borrow_mut().clear();
            let s = strings(lc.get());
            let (name, title) = match row.index() {
                0 => ("home", s.nav_home),
                1 => {
                    let _ = tx.send_blocking(UiCommand::LoadExplore);
                    ("explore", s.nav_explore)
                }
                2 => ("search", s.nav_search),
                3 => {
                    let _ = tx.send_blocking(UiCommand::LoadLibrary);
                    ("library", s.nav_library)
                }
                4 => {
                    let _ = tx.send_blocking(UiCommand::LoadReplay);
                    ("replay", s.nav_replay)
                }
                5 => ("ai_dj", s.nav_ai_dj),
                6 => ("equalizer", s.nav_equalizer),
                7 => ("jam", s.nav_listen_together),
                _ => ("settings", s.nav_settings),
            };
            *prev.borrow_mut() = name.to_string();
            st.set_visible_child_name(name);
            pt.set_text(title);
        });
    }

    // Keyboard shortcuts (Fix Medium #32: handles Caps Lock uppercase keysyms too!)
    let key_ctrl = gtk4::EventControllerKey::new();
    {
        let po = player_overlay.clone();
        let st = stack.clone();
        let nl = nav_list.clone();
        let rs = row_search.clone();
        let se = search_page.entry.clone();
        let tx = cmd_tx.clone();
        let bar_vol = bar_vol.clone();
        key_ctrl.connect_key_pressed(move |_, key, _code, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let typing = se.has_focus();

            if key == gdk::Key::Escape && po.root.is_visible() {
                po.root.set_visible(false);
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(key, gdk::Key::f | gdk::Key::F) {
                po.root.set_visible(false);
                nl.select_row(Some(&rs));
                st.set_visible_child_name("search");
                se.grab_focus();
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(key, gdk::Key::l | gdk::Key::L) {
                po.root.set_visible(true);
                po.show_pane(PlayerPane::Lyrics);
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(key, gdk::Key::r | gdk::Key::R) {
                po.root.set_visible(true);
                po.show_pane(PlayerPane::Related);
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(key, gdk::Key::m | gdk::Key::M) {
                let _ = tx.send_blocking(UiCommand::ToggleMiniWindow);
                return glib::Propagation::Stop;
            }
            if typing {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::space => {
                    let _ = tx.send_blocking(UiCommand::TogglePause);
                    glib::Propagation::Stop
                }
                gdk::Key::Left if ctrl => {
                    let _ = tx.send_blocking(UiCommand::Previous);
                    glib::Propagation::Stop
                }
                gdk::Key::Right if ctrl => {
                    let _ = tx.send_blocking(UiCommand::Next);
                    glib::Propagation::Stop
                }
                gdk::Key::Left => {
                    let _ = tx.send_blocking(UiCommand::SeekRelative(-5.0));
                    glib::Propagation::Stop
                }
                gdk::Key::Right => {
                    let _ = tx.send_blocking(UiCommand::SeekRelative(5.0));
                    glib::Propagation::Stop
                }
                gdk::Key::Up => {
                    let _ =
                        tx.send_blocking(UiCommand::SetVolume((bar_vol.value() + 5.0).min(100.0)));
                    glib::Propagation::Stop
                }
                gdk::Key::Down => {
                    let _ =
                        tx.send_blocking(UiCommand::SetVolume((bar_vol.value() - 5.0).max(0.0)));
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
    }
    window.add_controller(key_ctrl);

    // Close-to-tray behavior with real window_visible tracking (Fix Medium #27)
    let minimize_flag = Rc::new(Cell::new(backend.minimize_to_tray()));
    {
        let min_c = minimize_flag.clone();
        let tray_c = backend.tray.clone();
        let tx = cmd_tx.clone();
        window.connect_close_request(move |win| {
            if min_c.get() && tray_c.is_active() {
                win.set_visible(false);
                let _ = tx.send_blocking(UiCommand::SetWindowVisible(false));
                glib::Propagation::Stop
            } else {
                let _ = tx.send_blocking(UiCommand::Quit);
                glib::Propagation::Proceed
            }
        });
    }

    // Event loop on GTK4 main thread
    let app_weak = app.downgrade();
    let win_c = window.clone();
    let mini_c = mini.clone();
    let po_c = player_overlay.clone();
    let rt_c = backend.rt.clone();
    let art_c = backend.artwork.clone();
    let tx_ev = cmd_tx.clone();

    glib::spawn_future_local(async move {
        while let Ok(ev) = event_rx.recv().await {
            let lang = lang_cell.get();
            match ev {
                UiEvent::HomeLoading => home_page.set_loading(lang),
                UiEvent::HomeLoaded {
                    feed,
                    active_params,
                } => {
                    home_page.render_feed(
                        &feed,
                        &rt_c,
                        &art_c,
                        &tx_ev,
                        lang,
                        active_params.as_deref(),
                    );
                    stack.set_visible_child_name("home");
                }
                UiEvent::HomeFailed(_) => home_page.set_error(lang),
                UiEvent::ExploreLoaded { feed, moods } => {
                    explore_page.render(&feed, &moods, &rt_c, &art_c, &tx_ev, lang);
                }
                UiEvent::LibraryLoaded(snap) => {
                    library_page.render(snap, &rt_c, &art_c, &tx_ev, lang);
                }
                UiEvent::ReplayLoaded(stats) => {
                    replay_page.render(&stats, &rt_c, &art_c, &tx_ev, lang);
                }
                UiEvent::SearchLoading => search_page.set_loading(),
                UiEvent::SearchLoaded { hits, recent, .. } => {
                    search_page.render_results(&hits, &rt_c, &art_c, lang);
                    search_page.set_recent_searches(recent, lang);
                }
                UiEvent::RecentSearchesUpdated(recent) => {
                    search_page.set_recent_searches(recent, lang);
                }
                UiEvent::SearchFailed(_) => search_page.set_error(lang),
                UiEvent::SuggestionsLoaded(sug) => search_page.render_suggestions(&sug),
                UiEvent::DetailLoading => {
                    po_c.root.set_visible(false);
                    stack.set_visible_child_name("detail");
                    detail_page.set_loading();
                }
                UiEvent::AlbumOrPlaylistLoaded(page) | UiEvent::AlbumOrPlaylistAppended(page) => {
                    let entry = DetailEntry::AlbumOrPlaylist(page.browse_id.clone());
                    let mut ds = detail_stack.borrow_mut();
                    if ds.last().map(|e| format!("{e:?}")) != Some(format!("{entry:?}")) {
                        ds.push(entry);
                    }
                    page_title.set_text(&page.title);
                    detail_page.render_album_or_playlist(&page, &rt_c, &art_c, &tx_ev, lang);
                    stack.set_visible_child_name("detail");
                }
                UiEvent::ArtistLoaded(page) => {
                    let entry = DetailEntry::Artist(page.browse_id.clone());
                    let mut ds = detail_stack.borrow_mut();
                    if ds.last().map(|e| format!("{e:?}")) != Some(format!("{entry:?}")) {
                        ds.push(entry);
                    }
                    page_title.set_text(&page.name);
                    detail_page.render_artist(&page, &rt_c, &art_c, &tx_ev, lang);
                    stack.set_visible_child_name("detail");
                }
                UiEvent::ArtistAiReportLoaded(report) => {
                    detail_page.render_artist_ai_report(&report);
                }
                UiEvent::SongAiReportLoaded(report) => {
                    po_c.render_song_ai_report(&report, lang);
                }
                UiEvent::AiDjLoading => ai_dj_page.set_loading(lang),
                UiEvent::AiDjLoaded { plan, songs } => {
                    ai_dj_page.render_result(&plan, &songs, &rt_c, &art_c, &tx_ev, lang);
                }
                UiEvent::OpenAiDjWithSeed(song) => {
                    po_c.root.set_visible(false);
                    nav_list.select_row(Some(&row_dj));
                    let _ = tx_ev.send_blocking(UiCommand::RunAiDj {
                        prompt: format!("{} {}", song.artist, song.title),
                        seed: Some(song),
                    });
                }
                UiEvent::OpenEqualizer => {
                    po_c.root.set_visible(false);
                    nav_list.select_row(Some(&row_eq));
                }
                UiEvent::AiStatus(msg) => settings_page.set_ai_status(&msg),
                UiEvent::AccountBrowserLoginWaiting {
                    active,
                    open_url,
                    browser_name,
                } => {
                    settings_page.set_browser_login_waiting(active, browser_name.as_deref(), lang);
                    if active && open_url {
                        nav_list.select_row(Some(&row_settings));
                        let launcher = gtk4::UriLauncher::new(notava_core::YOUTUBE_MUSIC_LOGIN_URL);
                        launcher.launch(Some(&win_c), gio::Cancellable::NONE, |_| {});
                    }
                }
                UiEvent::AccountChanged { profile, signed_in } => {
                    signed_in_cell.set(signed_in);
                    settings_page.set_account(profile.as_ref(), signed_in, lang);
                    let lbl = if signed_in {
                        profile
                            .as_ref()
                            .map(|p| p.name.as_str())
                            .unwrap_or("YouTube Music")
                    } else {
                        strings(lang).sidebar_sign_in
                    };
                    acct_lbl.set_text(lbl);
                }
                UiEvent::LikeStatusChanged { video_id, liked } => {
                    let is_cur = current_song_rc
                        .borrow()
                        .as_ref()
                        .map(|s| s.video_id == video_id)
                        .unwrap_or(false);
                    if is_cur {
                        po_c.set_liked(liked, lang);
                        bar_like.set_icon_name(if liked {
                            "notava-heart-filled-symbolic"
                        } else {
                            "notava-heart-symbolic"
                        });
                        if liked {
                            bar_like.add_css_class("notava-liked-btn");
                        } else {
                            bar_like.remove_css_class("notava-liked-btn");
                        }
                    }
                }
                UiEvent::JamConnected {
                    code,
                    invite_link,
                    is_host,
                } => jam_page.set_connected(&code, &invite_link, is_host),
                UiEvent::JamMembers(m) => jam_page.set_members(&m, lang),
                UiEvent::JamDisconnected => jam_page.set_disconnected(),
                UiEvent::DetailFailed(msg) => detail_page.set_error(&msg),
                UiEvent::TrackChanged {
                    song,
                    queue,
                    current_index,
                    liked,
                } => {
                    *current_song_rc.borrow_mut() = song.clone();
                    let s = strings(lang);
                    if let Some(ref tr) = song {
                        bar_title.set_text(&tr.title);
                        bar_artist.set_text(&tr.artist);
                        load_picture(&rt_c, &art_c, &bar_art, tr.high_res_thumbnail());
                    } else {
                        bar_title.set_text(s.nothing_playing);
                        bar_artist.set_text(s.pick_a_track);
                        load_picture(&rt_c, &art_c, &bar_art, None);
                    }
                    bar_like.set_icon_name(if liked {
                        "notava-heart-filled-symbolic"
                    } else {
                        "notava-heart-symbolic"
                    });
                    if liked {
                        bar_like.add_css_class("notava-liked-btn");
                    } else {
                        bar_like.remove_css_class("notava-liked-btn");
                    }
                    po_c.set_liked(liked, lang);
                    po_c.update_track(song.as_ref(), &rt_c, &art_c, lang);
                    po_c.render_queue(&queue, current_index, &rt_c, &art_c, lang);
                    mini_c.update_track(song.as_ref(), &rt_c, &art_c, lang);
                }
                UiEvent::QueueUpdated {
                    queue,
                    current_index,
                    shuffle,
                    repeat,
                } => {
                    po_c.render_queue(&queue, current_index, &rt_c, &art_c, lang);
                    po_c.update_modes(shuffle, repeat);
                    if shuffle {
                        bar_shuffle.add_css_class("notava-toggle-active");
                    } else {
                        bar_shuffle.remove_css_class("notava-toggle-active");
                    }
                    match repeat {
                        RepeatMode::Off => {
                            bar_repeat.remove_css_class("notava-toggle-active");
                            bar_repeat.set_icon_name("notava-repeat-symbolic");
                        }
                        RepeatMode::All => {
                            bar_repeat.add_css_class("notava-toggle-active");
                            bar_repeat.set_icon_name("notava-repeat-symbolic");
                        }
                        RepeatMode::One => {
                            bar_repeat.add_css_class("notava-toggle-active");
                            bar_repeat.set_icon_name("notava-repeat-one-symbolic");
                        }
                    }
                }
                UiEvent::PlaybackUpdated(snap) => {
                    bar_play.set_icon_name(if snap.playing {
                        "notava-pause-symbolic"
                    } else {
                        "notava-play-symbolic"
                    });
                    if !bar_seeking.get() && snap.duration_secs > 0.0 {
                        bar_seek.set_range(0.0, snap.duration_secs);
                        bar_seek.set_value(snap.position_secs.min(snap.duration_secs));
                    }
                    bar_elapsed.set_text(&format_time(snap.position_secs));
                    bar_duration.set_text(&format_time(snap.duration_secs));
                    suppress_bar_vol.set(true);
                    bar_vol.set_value(snap.volume);
                    suppress_bar_vol.set(false);
                    po_c.update_snapshot(&snap);
                    mini_c.update_snapshot(&snap);
                }
                UiEvent::StreamLoading(loading) => {
                    if loading {
                        bar_artist.set_text(strings(lang).loading_stream);
                    } else if let Some(ref tr) = *current_song_rc.borrow() {
                        bar_artist.set_text(&tr.artist);
                    }
                }
                UiEvent::StreamError(msg) => {
                    if msg.contains("yt-dlp") {
                        ytdlp_banner.set_visible(true);
                    }
                    let toast = adw::Toast::new(&msg);
                    toast.set_timeout(5);
                    toast_overlay.add_toast(toast);
                }
                UiEvent::YtDlpStatus(status) => {
                    ytdlp_banner.set_visible(status.is_err());
                    settings_page.set_ytdlp_status(&status, lang);
                }
                UiEvent::UpdateChecking => settings_page.set_update_checking(lang),
                UiEvent::UpdateAvailable(info) => {
                    let s = strings(lang);
                    *available_update.borrow_mut() = Some(info.clone());
                    update_banner
                        .set_title(&format!("{} v{}", s.update_available_prefix, info.version));
                    update_banner.set_button_label(Some(s.update_btn));
                    update_banner.set_revealed(true);
                    settings_page.set_update_available(info, lang);
                }
                UiEvent::UpdateUpToDate { manual } => {
                    *available_update.borrow_mut() = None;
                    update_banner.set_revealed(false);
                    settings_page.set_update_up_to_date(lang);
                    if manual {
                        toast_overlay.add_toast(adw::Toast::new(strings(lang).update_up_to_date));
                    }
                }
                UiEvent::UpdateProgress(msg) => settings_page.set_update_progress(&msg),
                UiEvent::UpdateInstalled(ver) => {
                    update_banner.set_revealed(false);
                    show_restart_dialog(&win_c, &ver, &tx_ev, lang);
                }
                UiEvent::UpdateFailed {
                    message,
                    fallback_cmd,
                    release_url,
                } => {
                    settings_page.set_update_failed(&message, lang);
                    show_update_failed_dialog(
                        &win_c,
                        &toast_overlay,
                        &message,
                        fallback_cmd.as_deref(),
                        &release_url,
                        lang,
                    );
                }
                UiEvent::RelatedLoading(_) => po_c.set_related_loading(lang),
                UiEvent::RelatedLoaded { video_id, songs } => {
                    po_c.render_related(&video_id, &songs, &rt_c, &art_c, lang);
                }
                UiEvent::RelatedFailed { error, .. } => po_c.set_related_error(&error, lang),
                UiEvent::LyricsLoading(_) => po_c.set_lyrics_loading(lang),
                UiEvent::LyricsLoaded { lyrics, .. } => po_c.render_lyrics(lyrics, lang),
                UiEvent::GeniusLoaded { annotations, .. } => {
                    po_c.apply_genius_annotations(&annotations);
                }
                UiEvent::DesktopNotify { title, body } => {
                    if let Some(app) = app_weak.upgrade() {
                        let notif = gio::Notification::new(&title);
                        notif.set_body(Some(&body));
                        app.send_notification(Some("now-playing"), &notif);
                    }
                }
                UiEvent::Toast(msg) => {
                    let t = adw::Toast::new(&msg);
                    t.set_timeout(4);
                    toast_overlay.add_toast(t);
                }
                UiEvent::ThemeModeChanged(mode) => apply_theme(&win_c, &mini_c.window, mode),
                UiEvent::ReduceAnimationsChanged(r) => po_c.set_reduce_animations(r),
                UiEvent::LanguageChanged(new_lang) => {
                    lang_cell.set(new_lang);
                    let ns = strings(new_lang);
                    lbl_home.set_text(ns.nav_home);
                    lbl_explore.set_text(ns.nav_explore);
                    lbl_search.set_text(ns.nav_search);
                    lbl_lib.set_text(ns.nav_library);
                    lbl_replay.set_text(ns.nav_replay);
                    lbl_dj.set_text(ns.nav_ai_dj);
                    lbl_eq.set_text(ns.nav_equalizer);
                    lbl_jam.set_text(ns.nav_listen_together);
                    lbl_settings.set_text(ns.nav_settings);
                    if !signed_in_cell.get() {
                        acct_lbl.set_text(ns.sidebar_sign_in);
                    }
                    let cur_page = stack.visible_child_name().unwrap_or_default();
                    page_title.set_text(title_for_page(cur_page.as_str(), new_lang));
                    if current_song_rc.borrow().is_none() {
                        bar_title.set_text(ns.nothing_playing);
                        bar_artist.set_text(ns.pick_a_track);
                    }
                    bar_lyrics_btn.set_tooltip_text(Some(ns.tab_lyrics));
                    bar_queue_btn.set_tooltip_text(Some(ns.tab_queue));
                    bar_mini_btn.set_tooltip_text(Some(ns.mini_player));
                    bar_track_btn.set_tooltip_text(Some(ns.expand_player));
                    ytdlp_banner_lbl.set_text(ns.ytdlp_missing_banner);
                    update_banner.set_button_label(Some(ns.update_btn));
                    home_page.update_lang(new_lang);
                    explore_page.update_lang(new_lang);
                    search_page.update_lang(new_lang);
                    library_page.update_lang(new_lang);
                    replay_page.update_lang(new_lang);
                    ai_dj_page.update_lang(new_lang);
                    eq_page.update_lang(new_lang);
                    jam_page.update_lang(new_lang);
                    detail_page.update_lang(new_lang);
                    settings_page.update_lang(new_lang);
                    po_c.update_lang(new_lang);
                    mini_c.update_lang(new_lang, current_song_rc.borrow().is_some());
                }
                UiEvent::MinimizeToTrayChanged(enabled) => minimize_flag.set(enabled),
                UiEvent::ToggleMiniWindow => mini_c.toggle(),
                UiEvent::ToggleMainWindow => {
                    let next_vis = !win_c.is_visible();
                    win_c.set_visible(next_vis);
                    if next_vis {
                        win_c.present();
                    }
                    let _ = tx_ev.send_blocking(UiCommand::SetWindowVisible(next_vis));
                }
                UiEvent::ShowMainWindow => {
                    mini_c.window.set_visible(false);
                    win_c.set_visible(true);
                    win_c.present();
                    let _ = tx_ev.send_blocking(UiCommand::SetWindowVisible(true));
                }
                UiEvent::Quit => {
                    if let Some(app) = app_weak.upgrade() {
                        app.quit();
                    }
                }
            }
        }
    });

    // Startup bootstrap
    let _ = cmd_tx.send_blocking(UiCommand::CheckYtDlp);
    let _ = cmd_tx.send_blocking(UiCommand::LoadHome { params: None });
    let _ = cmd_tx.send_blocking(UiCommand::CheckForUpdates { manual: false });

    window
}

fn title_for_page(page: &str, lang: Lang) -> &'static str {
    let s = strings(lang);
    match page {
        "home" => s.nav_home,
        "explore" => s.nav_explore,
        "search" => s.nav_search,
        "library" => s.nav_library,
        "replay" => s.nav_replay,
        "ai_dj" => s.nav_ai_dj,
        "equalizer" => s.nav_equalizer,
        "jam" => s.nav_listen_together,
        "settings" => s.nav_settings,
        _ => s.app_name,
    }
}

fn make_nav_row(icon_name: &str, label: &str) -> (gtk4::ListBoxRow, gtk4::Label) {
    let row = gtk4::ListBoxRow::new();
    let box_h = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    box_h.set_margin_top(4);
    box_h.set_margin_bottom(4);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(18);
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_halign(gtk4::Align::Start);
    lbl.set_hexpand(true);
    box_h.append(&icon);
    box_h.append(&lbl);
    row.set_child(Some(&box_h));
    (row, lbl)
}

fn show_shortcuts_dialog(parent: &adw::ApplicationWindow, lang: Lang) {
    let s = strings(lang);
    let body = format!(
        "Space — {}\nCtrl+F — {}\nCtrl+L — {}\nCtrl+R — {}\nCtrl+M — {}\n← / → — {}\nCtrl+← / → — {}\n↑ / ↓ — {}\nEsc — {}",
        s.sc_play_pause,
        s.sc_search,
        s.sc_lyrics,
        s.sc_related,
        s.sc_mini,
        s.sc_seek,
        s.sc_prev_next,
        s.sc_volume,
        s.sc_close,
    );
    let dialog = adw::AlertDialog::new(Some(s.settings_shortcuts), Some(&body));
    dialog.add_response("ok", s.ok_btn);
    dialog.present(Some(parent));
}

fn show_update_dialog(
    parent: &adw::ApplicationWindow,
    info: &UpdateInfo,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let heading = format!("{} v{}", s.update_dialog_title, info.version);
    let notes: String = info.notes.trim().chars().take(600).collect();
    let dialog = adw::AlertDialog::new(Some(&heading), Some(&notes));
    dialog.add_response("later", s.update_later);
    dialog.add_response("update", s.update_btn);
    dialog.set_response_appearance("update", adw::ResponseAppearance::Suggested);
    let info_c = info.clone();
    let tx = cmd_tx.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "update" {
            let _ = tx.send_blocking(UiCommand::InstallUpdate(info_c.clone()));
        }
    });
    dialog.present(Some(parent));
}

fn show_restart_dialog(
    parent: &adw::ApplicationWindow,
    version: &str,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let dialog = adw::AlertDialog::new(
        Some(&format!("{} (v{version})", s.update_ready_title)),
        Some(s.update_ready_body),
    );
    dialog.add_response("later", s.update_later);
    dialog.add_response("restart", s.update_restart_now);
    dialog.set_response_appearance("restart", adw::ResponseAppearance::Suggested);
    let tx = cmd_tx.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "restart" {
            let _ = tx.send_blocking(UiCommand::RestartApp);
        }
    });
    dialog.present(Some(parent));
}

fn show_update_failed_dialog(
    parent: &adw::ApplicationWindow,
    toast_overlay: &adw::ToastOverlay,
    message: &str,
    fallback_cmd: Option<&str>,
    release_url: &str,
    lang: Lang,
) {
    let s = strings(lang);
    let body = if let Some(cmd) = fallback_cmd {
        format!("{message}\n\n{}\n{cmd}", s.update_manual_hint)
    } else {
        message.to_string()
    };
    let dialog = adw::AlertDialog::new(Some(s.update_failed_prefix), Some(&body));
    dialog.add_response("ok", s.ok_btn);
    if fallback_cmd.is_some() {
        dialog.add_response("copy", s.update_copy_cmd);
    }
    dialog.add_response("open", s.update_open_release);
    let cmd_owned = fallback_cmd.map(str::to_string);
    let url_owned = release_url.to_string();
    let to_c = toast_overlay.clone();
    let parent_c = parent.clone();
    dialog.connect_response(None, move |_, resp| match resp {
        "copy" => {
            if let Some(ref c) = cmd_owned {
                gtk4::prelude::WidgetExt::display(&parent_c)
                    .clipboard()
                    .set_text(c);
                to_c.add_toast(adw::Toast::new(s.update_copied_toast));
            }
        }
        "open" => {
            let launcher = gtk4::UriLauncher::new(&url_owned);
            launcher.launch(Some(&parent_c), gtk4::gio::Cancellable::NONE, |_| {});
        }
        _ => {}
    });
    dialog.present(Some(parent));
}
