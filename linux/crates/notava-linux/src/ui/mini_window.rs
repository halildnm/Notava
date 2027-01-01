use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::load_picture;
use gtk4::gdk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_audio::PlaybackSnapshot;
use notava_core::{strings, Lang, Song};

/// Compact draggable Mini Player window (`380×136`, title `"Notava Mini"`) with WindowHandle,
/// close & expand buttons, Like toggle, and keyboard shortcuts (`Space`, `Ctrl+M`, `Escape`).
#[derive(Clone)]
pub struct MiniWindow {
    pub window: adw::Window,
    art: gtk4::Picture,
    title: gtk4::Label,
    artist: gtk4::Label,
    play_btn: gtk4::Button,
    expand_btn: gtk4::Button,
    close_btn: gtk4::Button,
    progress: gtk4::ProgressBar,
}

impl MiniWindow {
    pub fn new(
        app: &adw::Application,
        cmd_tx: async_channel::Sender<UiCommand>,
        lang: Lang,
    ) -> Self {
        let s = strings(lang);
        let window = adw::Window::builder()
            .application(app)
            .title(s.mini_window_title)
            .default_width(380)
            .default_height(136)
            .resizable(false)
            .build();
        window.add_css_class("notava-mini-window");

        // Closing the mini window just hides it instead of quitting the app.
        let win_c = window.clone();
        window.connect_close_request(move |_| {
            win_c.set_visible(false);
            gtk4::glib::Propagation::Stop
        });

        // Keyboard shortcuts inside Mini Player
        let key_ctrl = gtk4::EventControllerKey::new();
        let win_k = window.clone();
        let tx_k = cmd_tx.clone();
        key_ctrl.connect_key_pressed(move |_, key, _code, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            if key == gdk::Key::space {
                let _ = tx_k.send_blocking(UiCommand::TogglePause);
                return gtk4::glib::Propagation::Stop;
            }
            if key == gdk::Key::Escape {
                win_k.set_visible(false);
                return gtk4::glib::Propagation::Stop;
            }
            if ctrl && matches!(key, gdk::Key::m | gdk::Key::M) {
                win_k.set_visible(false);
                let _ = tx_k.send_blocking(UiCommand::ShowMainWindow);
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        window.add_controller(key_ctrl);

        let handle = gtk4::WindowHandle::new();
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let body = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        body.set_margin_start(14);
        body.set_margin_end(10);
        body.set_margin_top(12);
        body.set_margin_bottom(10);
        body.set_valign(gtk4::Align::Center);
        body.set_vexpand(true);

        let art = gtk4::Picture::new();
        art.set_content_fit(gtk4::ContentFit::Cover);
        art.set_can_shrink(true);
        art.set_size_request(76, 76);
        art.add_css_class("notava-art-mini");
        art.set_overflow(gtk4::Overflow::Hidden);
        body.append(&art);

        let right = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        right.set_hexpand(true);
        right.set_valign(gtk4::Align::Center);

        let top_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        meta.set_hexpand(true);
        let title = gtk4::Label::new(Some(s.nothing_playing));
        title.add_css_class("notava-track-title");
        title.set_halign(gtk4::Align::Start);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let artist = gtk4::Label::new(Some(s.app_name));
        artist.add_css_class("notava-track-sub");
        artist.set_halign(gtk4::Align::Start);
        artist.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        meta.append(&title);
        meta.append(&artist);
        top_row.append(&meta);

        let close_btn = gtk4::Button::from_icon_name("notava-close-symbolic");
        close_btn.add_css_class("flat");
        close_btn.set_valign(gtk4::Align::Start);
        close_btn.set_tooltip_text(Some(s.sc_close));
        let win_cl = window.clone();
        close_btn.connect_clicked(move |_| {
            win_cl.set_visible(false);
        });
        top_row.append(&close_btn);
        right.append(&top_row);

        let controls = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        controls.set_margin_top(4);
        let prev_btn = gtk4::Button::from_icon_name("notava-prev-symbolic");
        prev_btn.add_css_class("flat");
        prev_btn.set_valign(gtk4::Align::Center);
        let tx = cmd_tx.clone();
        prev_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::Previous);
        });

        let play_btn = gtk4::Button::from_icon_name("notava-play-symbolic");
        play_btn.add_css_class("notava-play-btn");
        play_btn.set_valign(gtk4::Align::Center);
        let tx = cmd_tx.clone();
        play_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::TogglePause);
        });

        let next_btn = gtk4::Button::from_icon_name("notava-next-symbolic");
        next_btn.add_css_class("flat");
        next_btn.set_valign(gtk4::Align::Center);
        let tx = cmd_tx.clone();
        next_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::Next);
        });

        let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let expand_btn = gtk4::Button::from_icon_name("notava-expand-symbolic");
        expand_btn.add_css_class("flat");
        expand_btn.set_valign(gtk4::Align::Center);
        expand_btn.set_tooltip_text(Some(s.show_window));
        let win_ex = window.clone();
        let tx = cmd_tx.clone();
        expand_btn.connect_clicked(move |_| {
            win_ex.set_visible(false);
            let _ = tx.send_blocking(UiCommand::ShowMainWindow);
        });

        controls.append(&prev_btn);
        controls.append(&play_btn);
        controls.append(&next_btn);
        controls.append(&spacer);
        controls.append(&expand_btn);
        right.append(&controls);

        body.append(&right);
        root.append(&body);

        let progress = gtk4::ProgressBar::new();
        progress.set_fraction(0.0);
        root.append(&progress);

        handle.set_child(Some(&root));
        window.set_content(Some(&handle));

        Self {
            window,
            art,
            title,
            artist,
            play_btn,
            expand_btn,
            close_btn,
            progress,
        }
    }

    pub fn update_lang(&self, lang: Lang, has_song: bool) {
        let s = strings(lang);
        self.window.set_title(Some(s.mini_window_title));
        self.expand_btn.set_tooltip_text(Some(s.show_window));
        self.close_btn.set_tooltip_text(Some(s.sc_close));
        if !has_song {
            self.title.set_text(s.nothing_playing);
            self.artist.set_text(s.app_name);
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
        if let Some(track) = song {
            self.title.set_text(&track.title);
            self.artist.set_text(&track.artist);
            load_picture(rt, artwork, &self.art, track.high_res_thumbnail());
        } else {
            self.title.set_text(s.nothing_playing);
            self.artist.set_text(s.app_name);
            load_picture(rt, artwork, &self.art, None);
        }
    }

    pub fn update_snapshot(&self, snap: &PlaybackSnapshot) {
        self.play_btn.set_icon_name(if snap.playing {
            "notava-pause-symbolic"
        } else {
            "notava-play-symbolic"
        });
        let frac = if snap.duration_secs > 0.0 {
            (snap.position_secs / snap.duration_secs).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.progress.set_fraction(frac);
    }

    pub fn toggle(&self) {
        if self.window.is_visible() {
            self.window.set_visible(false);
        } else {
            self.window.present();
        }
    }
}
