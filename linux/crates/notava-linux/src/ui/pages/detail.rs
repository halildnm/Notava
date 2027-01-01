use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::{art_widget, attach_song_context_menu, forward_vertical_scroll};
use crate::ui::pages::home::build_shelf_card;
use gtk4::prelude::*;
use notava_ai::ArtistAiReport;
use notava_core::{strings, AlbumOrPlaylistPage, ArtistPage, Lang, Song};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
pub struct DetailPage {
    pub root: gtk4::Box,
    scroll: gtk4::ScrolledWindow,
    content: gtk4::Box,
    back_btn: gtk4::Button,
    ai_report_slot: Rc<RefCell<Option<gtk4::Box>>>,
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
            scroll,
            content,
            back_btn,
            ai_report_slot: Rc::new(RefCell::new(None)),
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
        lbl.add_css_class("notava-card-sub");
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
            172,
            "notava-art-large",
        ));

        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        meta.set_valign(gtk4::Align::Center);
        let title = gtk4::Label::new(Some(&page.title));
        title.add_css_class("notava-display-title");
        title.set_halign(gtk4::Align::Start);
        title.set_wrap(true);
        meta.append(&title);
        if !page.subtitle.is_empty() {
            let sub = gtk4::Label::new(Some(&page.subtitle));
            sub.add_css_class("notava-card-sub");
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
        play_btn.add_css_class("notava-accent-btn");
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

        let save_btn = gtk4::Button::with_label(s.save);
        save_btn.add_css_class("notava-chip");
        let bid = page.browse_id.clone();
        let tx = cmd_tx.clone();
        save_btn.connect_clicked(move |b| {
            b.set_label(s.saved);
            let _ = tx.send_blocking(UiCommand::SavePlaylistToAccount(bid.clone()));
        });
        actions.append(&save_btn);

        let dl_btn = gtk4::Button::with_label(s.download_song);
        dl_btn.add_css_class("notava-chip");
        let tracks_dl = page.tracks.clone();
        let tx = cmd_tx.clone();
        dl_btn.connect_clicked(move |_| {
            for song in tracks_dl.iter().take(30) {
                let _ = tx.send_blocking(UiCommand::DownloadSong(song.clone()));
            }
        });
        actions.append(&dl_btn);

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

        if let Some(ref token) = page.continuation {
            let more = gtk4::Button::with_label(s.load_more);
            more.add_css_class("notava-chip");
            more.set_halign(gtk4::Align::Center);
            let tok = token.clone();
            let tx = cmd_tx.clone();
            more.connect_clicked(move |b| {
                b.set_sensitive(false);
                let _ = tx.send_blocking(UiCommand::LoadDetailMore(tok.clone()));
            });
            self.content.append(&more);
        }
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
            172,
            "notava-art-large",
        ));

        let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        meta.set_valign(gtk4::Align::Center);
        let name = gtk4::Label::new(Some(&page.name));
        name.add_css_class("notava-display-title");
        name.set_halign(gtk4::Align::Start);
        meta.append(&name);
        if let Some(ref listeners) = page.monthly_listeners {
            // Fix duplicate "7,25 Mn abone aylık dinleyici" when string already includes label
            let lower = listeners.to_lowercase();
            let text = if lower.contains("abone")
                || lower.contains("subscriber")
                || lower.contains("listener")
                || lower.contains("dinleyici")
                || lower.contains("audience")
            {
                listeners.clone()
            } else {
                format!("{listeners} {}", s.monthly_listeners)
            };
            let l = gtk4::Label::new(Some(&text));
            l.add_css_class("notava-card-sub");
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

        let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        if let Some(first) = page.top_songs.first().cloned() {
            let play_btn = gtk4::Button::with_label(s.radio);
            play_btn.add_css_class("notava-accent-btn");
            let tx = cmd_tx.clone();
            play_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(first.clone()));
            });
            actions.append(&play_btn);
        }
        let sub_btn = gtk4::Button::with_label(s.subscribe);
        sub_btn.add_css_class("notava-chip");
        let cid = page.browse_id.clone();
        let tx = cmd_tx.clone();
        sub_btn.connect_clicked(move |b| {
            b.set_label(s.saved);
            let _ = tx.send_blocking(UiCommand::SubscribeArtist(cid.clone()));
        });
        actions.append(&sub_btn);

        let ai_btn = gtk4::Button::with_label(s.ai_analyze_artist);
        ai_btn.add_css_class("notava-chip");
        let page_c = page.clone();
        let tx = cmd_tx.clone();
        ai_btn.connect_clicked(move |b| {
            b.set_sensitive(false);
            let _ = tx.send_blocking(UiCommand::RequestArtistAiReport(page_c.clone()));
        });
        actions.append(&ai_btn);

        meta.append(&actions);
        header.append(&meta);
        self.content.append(&header);

        let ai_slot = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        ai_slot.set_visible(false);
        ai_slot.add_css_class("notava-surface-card");
        *self.ai_report_slot.borrow_mut() = Some(ai_slot.clone());
        self.content.append(&ai_slot);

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
            let shelf_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
            let h = gtk4::Label::new(Some(&shelf.title));
            h.add_css_class("notava-shelf-title");
            h.set_halign(gtk4::Align::Start);
            shelf_box.append(&h);

            let row_scroll = gtk4::ScrolledWindow::builder()
                .hscrollbar_policy(gtk4::PolicyType::Automatic)
                .vscrollbar_policy(gtk4::PolicyType::Never)
                .build();
            forward_vertical_scroll(&row_scroll, &self.scroll);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
            for item in &shelf.items {
                row.append(&build_shelf_card(item, rt, artwork, cmd_tx));
            }
            row_scroll.set_child(Some(&row));
            shelf_box.append(&row_scroll);
            self.content.append(&shelf_box);
        }
    }

    pub fn render_artist_ai_report(&self, report: &ArtistAiReport) {
        let Some(slot) = self.ai_report_slot.borrow().clone() else {
            return;
        };
        while let Some(c) = slot.first_child() {
            slot.remove(&c);
        }
        let header = gtk4::Label::new(Some(&format!(
            "✨ {} · {}",
            report.primary_genre, report.source_label
        )));
        header.add_css_class("notava-card-sub");
        header.set_halign(gtk4::Align::Start);
        slot.append(&header);

        let ov = gtk4::Label::new(Some(&report.overview));
        ov.set_wrap(true);
        ov.set_halign(gtk4::Align::Start);
        slot.append(&ov);

        if !report.musical_style.is_empty() {
            let st = gtk4::Label::new(Some(&report.musical_style));
            st.add_css_class("notava-card-sub");
            st.set_wrap(true);
            st.set_halign(gtk4::Align::Start);
            slot.append(&st);
        }
        if !report.key_milestones.is_empty() {
            let m = gtk4::Label::new(Some(&format!("• {}", report.key_milestones.join("  •  "))));
            m.add_css_class("notava-card-sub");
            m.set_wrap(true);
            m.set_halign(gtk4::Align::Start);
            slot.append(&m);
        }
        slot.set_visible(true);
    }

    fn clear(&self) {
        *self.ai_report_slot.borrow_mut() = None;
        while let Some(c) = self.content.first_child() {
            self.content.remove(&c);
        }
    }
}

pub fn build_track_row(
    idx: usize,
    song: &Song,
    all_tracks: &[Song],
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) -> gtk4::Button {
    let row = gtk4::Button::new();
    row.add_css_class("flat");
    row.add_css_class("notava-track-row");

    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
    let num = gtk4::Label::new(Some(&format!("{}", idx + 1)));
    num.add_css_class("notava-rank-badge");
    num.set_halign(gtk4::Align::End);
    inner.append(&num);

    inner.append(&art_widget(
        rt,
        artwork,
        song.thumbnail_url.clone(),
        44,
        "notava-art-row",
    ));

    let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    meta.set_hexpand(true);
    meta.set_valign(gtk4::Align::Center);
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

    if let Some(ref dur) = song.duration_text {
        let d = gtk4::Label::new(Some(dur));
        d.add_css_class("notava-time-label");
        inner.append(&d);
    }

    row.set_child(Some(&inner));

    let songs_c = all_tracks.to_vec();
    let tx = cmd_tx.clone();
    row.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::PlayTracks {
            songs: songs_c.clone(),
            start_index: idx,
        });
    });
    attach_song_context_menu(&row, song.clone(), lang, cmd_tx.clone());
    row
}
