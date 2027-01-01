use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::{art_widget, attach_song_context_menu};
use crate::ui::pages::home::build_shelf_card;
use gtk4::prelude::*;
use notava_core::{strings, AlbumOrPlaylistPage, ArtistPage, Lang, Song};

#[derive(Clone)]
pub struct DetailPage {
    pub root: gtk4::Box,
    content: gtk4::Box,
    back_btn: gtk4::Button,
}

impl DetailPage {
    pub fn new(on_back: impl Fn() + 'static, lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        root.set_vexpand(true);
        root.set_hexpand(true);

        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        top.set_margin_start(20);
        top.set_margin_end(20);
        top.set_margin_top(12);
        let back_btn = gtk4::Button::with_label(&format!("← {}", s.back));
        back_btn.add_css_class("flat");
        back_btn.connect_clicked(move |_| on_back());
        top.append(&back_btn);
        root.append(&top);

        let scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 20);
        content.set_margin_start(24);
        content.set_margin_end(24);
        content.set_margin_bottom(28);
        scroll.set_child(Some(&content));
        root.append(&scroll);

        Self {
            root,
            content,
            back_btn,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        self.back_btn
            .set_label(&format!("← {}", strings(lang).back));
    }

    pub fn set_loading(&self) {
        self.clear();
        let sp = gtk4::Spinner::new();
        sp.set_size_request(32, 32);
        sp.set_halign(gtk4::Align::Center);
        sp.set_margin_top(80);
        sp.start();
        self.content.append(&sp);
    }

    pub fn set_error(&self, msg: &str) {
        self.clear();
        let lbl = gtk4::Label::new(Some(msg));
        lbl.add_css_class("notava-dim-label");
        lbl.set_margin_top(80);
        self.content.append(&lbl);
    }

    pub fn render_album_or_playlist(
        &self,
        page: &AlbumOrPlaylistPage,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        self.clear();

        let header = gtk4::Box::new(gtk4::Orientation::Horizontal, 20);
        header.append(&art_widget(
            rt,
            artwork,
            page.thumbnail_url.clone(),
            168,
            "notava-art-large",
        ));

        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        meta.set_valign(gtk4::Align::Center);
        let title = gtk4::Label::new(Some(&page.title));
        title.add_css_class("notava-hero-title");
        title.set_halign(gtk4::Align::Start);
        title.set_wrap(true);
        meta.append(&title);
        if !page.subtitle.is_empty() {
            let sub = gtk4::Label::new(Some(&page.subtitle));
            sub.add_css_class("notava-dim-label");
            sub.set_halign(gtk4::Align::Start);
            meta.append(&sub);
        }
        if let Some(ref desc) = page.description {
            let d = gtk4::Label::new(Some(desc));
            d.add_css_class("notava-card-sub");
            d.set_halign(gtk4::Align::Start);
            d.set_wrap(true);
            d.set_max_width_chars(64);
            d.set_lines(3);
            d.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            meta.append(&d);
        }

        let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        actions.set_margin_top(6);
        let play_btn = gtk4::Button::with_label(s.play_all);
        play_btn.add_css_class("notava-chip");
        play_btn.add_css_class("notava-chip-active");
        let tracks_c = page.tracks.clone();
        let tx = cmd_tx.clone();
        play_btn.connect_clicked(move |_| {
            if !tracks_c.is_empty() {
                let _ = tx.send_blocking(UiCommand::PlayTracks {
                    songs: tracks_c.clone(),
                    start_index: 0,
                });
            }
        });
        actions.append(&play_btn);
        meta.append(&actions);
        header.append(&meta);
        self.content.append(&header);

        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        for (idx, song) in page.tracks.iter().enumerate() {
            list.append(&build_track_row(
                idx,
                song,
                &page.tracks,
                rt,
                artwork,
                cmd_tx,
                lang,
            ));
        }
        self.content.append(&list);
    }

    pub fn render_artist(
        &self,
        page: &ArtistPage,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        self.clear();

        let header = gtk4::Box::new(gtk4::Orientation::Horizontal, 20);
        header.append(&art_widget(
            rt,
            artwork,
            page.thumbnail_url.clone(),
            168,
            "notava-art-large",
        ));

        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        meta.set_valign(gtk4::Align::Center);
        let name = gtk4::Label::new(Some(&page.name));
        name.add_css_class("notava-hero-title");
        name.set_halign(gtk4::Align::Start);
        meta.append(&name);
        if let Some(ref listeners) = page.monthly_listeners {
            let l = gtk4::Label::new(Some(&format!("{listeners} {}", s.monthly_listeners)));
            l.add_css_class("notava-dim-label");
            l.set_halign(gtk4::Align::Start);
            meta.append(&l);
        }
        if let Some(ref desc) = page.description {
            let d = gtk4::Label::new(Some(desc));
            d.add_css_class("notava-card-sub");
            d.set_halign(gtk4::Align::Start);
            d.set_wrap(true);
            d.set_max_width_chars(64);
            d.set_lines(3);
            d.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            meta.append(&d);
        }

        if let Some(first) = page.top_songs.first().cloned() {
            let play_btn = gtk4::Button::with_label(s.radio);
            play_btn.add_css_class("notava-chip");
            play_btn.add_css_class("notava-chip-active");
            play_btn.set_halign(gtk4::Align::Start);
            let tx = cmd_tx.clone();
            play_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(first.clone()));
            });
            meta.append(&play_btn);
        }
        header.append(&meta);
        self.content.append(&header);

        if !page.top_songs.is_empty() {
            let h = gtk4::Label::new(Some(s.top_songs));
            h.add_css_class("notava-shelf-title");
            h.set_halign(gtk4::Align::Start);
            self.content.append(&h);

            let list = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
            for (idx, song) in page.top_songs.iter().enumerate() {
                list.append(&build_track_row(
                    idx,
                    song,
                    &page.top_songs,
                    rt,
                    artwork,
                    cmd_tx,
                    lang,
                ));
            }
            self.content.append(&list);
        }

        for shelf in &page.shelves {
            let sb = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
            let h = gtk4::Label::new(Some(&shelf.title));
            h.add_css_class("notava-shelf-title");
            h.set_halign(gtk4::Align::Start);
            sb.append(&h);

            let rs = gtk4::ScrolledWindow::builder()
                .hscrollbar_policy(gtk4::PolicyType::Automatic)
                .vscrollbar_policy(gtk4::PolicyType::Never)
                .build();
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
            for item in &shelf.items {
                row.append(&build_shelf_card(item, rt, artwork, cmd_tx));
            }
            rs.set_child(Some(&row));
            sb.append(&rs);
            self.content.append(&sb);
        }
    }

    fn clear(&self) {
        while let Some(c) = self.content.first_child() {
            self.content.remove(&c);
        }
    }
}

fn build_track_row(
    idx: usize,
    song: &Song,
    all_tracks: &[Song],
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) -> gtk4::Box {
    let s = strings(lang);
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    row.add_css_class("notava-track-row");

    let btn = gtk4::Button::new();
    btn.add_css_class("flat");
    btn.set_hexpand(true);
    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let num = gtk4::Label::new(Some(&(idx + 1).to_string()));
    num.add_css_class("notava-time-label");
    num.set_width_chars(3);
    inner.append(&num);
    inner.append(&art_widget(
        rt,
        artwork,
        song.thumbnail_url.clone(),
        40,
        "notava-art-mini",
    ));
    let txt = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    txt.set_valign(gtk4::Align::Center);
    txt.set_hexpand(true);
    let t = gtk4::Label::new(Some(&song.title));
    t.add_css_class("notava-track-title");
    t.set_halign(gtk4::Align::Start);
    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let a = gtk4::Label::new(Some(&song.artist));
    a.add_css_class("notava-track-sub");
    a.set_halign(gtk4::Align::Start);
    a.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    txt.append(&t);
    txt.append(&a);
    inner.append(&txt);
    if let Some(ref dur) = song.duration_text {
        let dl = gtk4::Label::new(Some(dur));
        dl.add_css_class("notava-time-label");
        inner.append(&dl);
    }
    btn.set_child(Some(&inner));

    let tracks_c = all_tracks.to_vec();
    let tx = cmd_tx.clone();
    btn.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::PlayTracks {
            songs: tracks_c.clone(),
            start_index: idx,
        });
    });
    attach_song_context_menu(&btn, song.clone(), lang, cmd_tx.clone());

    let next_btn = gtk4::Button::from_icon_name("list-add-symbolic");
    next_btn.add_css_class("flat");
    next_btn.set_tooltip_text(Some(s.play_next));
    let song_c = song.clone();
    let tx = cmd_tx.clone();
    next_btn.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::PlayNext(song_c.clone()));
    });

    row.append(&btn);
    row.append(&next_btn);
    row
}
