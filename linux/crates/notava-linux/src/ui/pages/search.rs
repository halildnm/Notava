use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::{art_widget, attach_song_context_menu};
use gtk4::glib;
use gtk4::prelude::*;
use notava_core::{strings, BrowseKind, Lang, SearchFilter, SearchHit, SearchSuggestions};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
pub struct SearchPage {
    pub root: gtk4::Box,
    pub entry: gtk4::SearchEntry,
    suggestions_box: gtk4::Box,
    results_box: gtk4::Box,
    filter_buttons: Vec<(SearchFilter, gtk4::Button)>,
    current_filter: Rc<RefCell<SearchFilter>>,
}

impl SearchPage {
    pub fn new(cmd_tx: async_channel::Sender<UiCommand>, lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        root.set_vexpand(true);
        root.set_hexpand(true);
        root.set_margin_start(24);
        root.set_margin_end(24);
        root.set_margin_top(16);

        let entry = gtk4::SearchEntry::new();
        entry.set_placeholder_text(Some(s.search_placeholder));
        entry.set_hexpand(true);
        root.append(&entry);

        let current_filter = Rc::new(RefCell::new(SearchFilter::All));
        let filter_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let filters = [
            (SearchFilter::All, s.filter_all),
            (SearchFilter::Songs, s.filter_songs),
            (SearchFilter::Videos, s.filter_videos),
            (SearchFilter::Albums, s.filter_albums),
            (SearchFilter::Artists, s.filter_artists),
            (SearchFilter::Playlists, s.filter_playlists),
        ];
        let mut filter_buttons = Vec::new();
        for (f, label) in filters {
            let btn = gtk4::Button::with_label(label);
            btn.add_css_class("notava-chip");
            if f == SearchFilter::All {
                btn.add_css_class("notava-chip-active");
            }
            filter_row.append(&btn);
            filter_buttons.push((f, btn));
        }
        root.append(&filter_row);

        let sug_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .build();
        let suggestions_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        sug_scroll.set_child(Some(&suggestions_box));
        root.append(&sug_scroll);

        let scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let results_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        results_box.set_margin_bottom(24);
        let prompt = gtk4::Label::new(Some(s.search_empty_prompt));
        prompt.add_css_class("notava-dim-label");
        prompt.set_margin_top(64);
        results_box.append(&prompt);
        scroll.set_child(Some(&results_box));
        root.append(&scroll);

        // Wire filter buttons
        let buttons_clone = filter_buttons.clone();
        for (f, btn) in &filter_buttons {
            let f = *f;
            let cf = current_filter.clone();
            let entry_c = entry.clone();
            let tx = cmd_tx.clone();
            let all_btns = buttons_clone.clone();
            btn.connect_clicked(move |_| {
                *cf.borrow_mut() = f;
                for (bf, b) in &all_btns {
                    if *bf == f {
                        b.add_css_class("notava-chip-active");
                    } else {
                        b.remove_css_class("notava-chip-active");
                    }
                }
                let q = entry_c.text().to_string();
                if !q.trim().is_empty() {
                    let _ = tx.send_blocking(UiCommand::Search {
                        query: q,
                        filter: f,
                    });
                }
            });
        }

        // Submit on Enter
        let cf = current_filter.clone();
        let tx = cmd_tx.clone();
        entry.connect_activate(move |e| {
            let q = e.text().to_string();
            if !q.trim().is_empty() {
                let _ = tx.send_blocking(UiCommand::Search {
                    query: q,
                    filter: *cf.borrow(),
                });
            }
        });

        // Debounced live typeahead suggestions
        let debounce_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let tx = cmd_tx.clone();
        entry.connect_search_changed(move |e| {
            if let Some(id) = debounce_source.borrow_mut().take() {
                id.remove();
            }
            let text = e.text().to_string();
            if text.trim().len() < 2 {
                return;
            }
            let tx_c = tx.clone();
            let slot = debounce_source.clone();
            let src =
                glib::timeout_add_local_once(std::time::Duration::from_millis(280), move || {
                    *slot.borrow_mut() = None;
                    let _ = tx_c.send_blocking(UiCommand::FetchSuggestions(text));
                });
            *debounce_source.borrow_mut() = Some(src);
        });

        Self {
            root,
            entry,
            suggestions_box,
            results_box,
            filter_buttons,
            current_filter,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.entry.set_placeholder_text(Some(s.search_placeholder));
        let labels = [
            s.filter_all,
            s.filter_songs,
            s.filter_videos,
            s.filter_albums,
            s.filter_artists,
            s.filter_playlists,
        ];
        for ((_, btn), lbl) in self.filter_buttons.iter().zip(labels) {
            btn.set_label(lbl);
        }
    }

    pub fn focus(&self) {
        self.entry.grab_focus();
    }

    pub fn render_suggestions(
        &self,
        suggestions: &SearchSuggestions,
        cmd_tx: &async_channel::Sender<UiCommand>,
    ) {
        while let Some(c) = self.suggestions_box.first_child() {
            self.suggestions_box.remove(&c);
        }
        for q in suggestions.queries.iter().take(6) {
            let btn = gtk4::Button::with_label(q);
            btn.add_css_class("notava-chip");
            let entry_c = self.entry.clone();
            let cf = self.current_filter.clone();
            let tx = cmd_tx.clone();
            let query = q.clone();
            btn.connect_clicked(move |_| {
                entry_c.set_text(&query);
                let _ = tx.send_blocking(UiCommand::Search {
                    query: query.clone(),
                    filter: *cf.borrow(),
                });
            });
            self.suggestions_box.append(&btn);
        }
    }

    pub fn set_loading(&self) {
        self.clear_results();
        let sp = gtk4::Spinner::new();
        sp.set_size_request(28, 28);
        sp.set_halign(gtk4::Align::Center);
        sp.set_margin_top(60);
        sp.start();
        self.results_box.append(&sp);
    }

    pub fn set_error(&self, lang: Lang) {
        self.clear_results();
        let lbl = gtk4::Label::new(Some(strings(lang).search_error));
        lbl.add_css_class("notava-dim-label");
        lbl.set_margin_top(60);
        self.results_box.append(&lbl);
    }

    pub fn render_hits(
        &self,
        hits: &[SearchHit],
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        self.clear_results();
        if hits.is_empty() {
            let lbl = gtk4::Label::new(Some(s.search_no_results));
            lbl.add_css_class("notava-dim-label");
            lbl.set_margin_top(60);
            self.results_box.append(&lbl);
            return;
        }

        for hit in hits {
            match hit {
                SearchHit::Track(song) => {
                    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
                    row.add_css_class("notava-track-row");

                    let main_btn = gtk4::Button::new();
                    main_btn.add_css_class("flat");
                    main_btn.set_hexpand(true);
                    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
                    content.append(&art_widget(
                        rt,
                        artwork,
                        song.thumbnail_url.clone(),
                        46,
                        "notava-art-mini",
                    ));
                    let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                    text_col.set_valign(gtk4::Align::Center);
                    let title = gtk4::Label::new(Some(&song.title));
                    title.add_css_class("notava-track-title");
                    title.set_halign(gtk4::Align::Start);
                    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let sub_text = match &song.duration_text {
                        Some(d) => format!("{} • {d}", song.artist),
                        None => song.artist.clone(),
                    };
                    let sub = gtk4::Label::new(Some(&sub_text));
                    sub.add_css_class("notava-track-sub");
                    sub.set_halign(gtk4::Align::Start);
                    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    text_col.append(&title);
                    text_col.append(&sub);
                    content.append(&text_col);
                    main_btn.set_child(Some(&content));
                    let song_c = song.clone();
                    let tx = cmd_tx.clone();
                    main_btn.connect_clicked(move |_| {
                        let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(song_c.clone()));
                    });

                    attach_song_context_menu(&main_btn, song.clone(), lang, cmd_tx.clone());

                    let next_btn = gtk4::Button::from_icon_name("list-add-symbolic");
                    next_btn.add_css_class("flat");
                    next_btn.set_tooltip_text(Some(s.play_next));
                    let song_n = song.clone();
                    let tx = cmd_tx.clone();
                    next_btn.connect_clicked(move |_| {
                        let _ = tx.send_blocking(UiCommand::PlayNext(song_n.clone()));
                    });

                    row.append(&main_btn);
                    row.append(&next_btn);
                    self.results_box.append(&row);
                }
                SearchHit::Browse {
                    browse_id,
                    title,
                    subtitle,
                    thumbnail_url,
                    kind,
                } => {
                    let btn = gtk4::Button::new();
                    btn.add_css_class("flat");
                    btn.add_css_class("notava-track-row");
                    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
                    content.append(&art_widget(
                        rt,
                        artwork,
                        thumbnail_url.clone(),
                        46,
                        "notava-art-mini",
                    ));
                    let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                    text_col.set_valign(gtk4::Align::Center);
                    let t_lbl = gtk4::Label::new(Some(title));
                    t_lbl.add_css_class("notava-track-title");
                    t_lbl.set_halign(gtk4::Align::Start);
                    t_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let kind_lbl = match kind {
                        BrowseKind::Artist => s.artist_label,
                        BrowseKind::Album => s.album_label,
                        BrowseKind::Playlist => s.playlist_label,
                        BrowseKind::Other => "",
                    };
                    let sub_txt = if subtitle.is_empty() {
                        kind_lbl.to_string()
                    } else {
                        subtitle.clone()
                    };
                    let s_lbl = gtk4::Label::new(Some(&sub_txt));
                    s_lbl.add_css_class("notava-track-sub");
                    s_lbl.set_halign(gtk4::Align::Start);
                    s_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    text_col.append(&t_lbl);
                    text_col.append(&s_lbl);
                    content.append(&text_col);
                    btn.set_child(Some(&content));
                    let bid = browse_id.clone();
                    let is_artist = *kind == BrowseKind::Artist;
                    let tx = cmd_tx.clone();
                    btn.connect_clicked(move |_| {
                        if is_artist {
                            let _ = tx.send_blocking(UiCommand::OpenArtist(bid.clone()));
                        } else {
                            let _ = tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(bid.clone()));
                        }
                    });
                    self.results_box.append(&btn);
                }
            }
        }
    }

    fn clear_results(&self) {
        while let Some(c) = self.results_box.first_child() {
            self.results_box.remove(&c);
        }
    }
}
