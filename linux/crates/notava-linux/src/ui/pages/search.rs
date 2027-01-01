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
    heading: gtk4::Label,
    pub entry: gtk4::SearchEntry,
    suggestions_box: gtk4::Box,
    results_box: gtk4::Box,
    filter_buttons: Vec<(SearchFilter, gtk4::Button)>,
    current_filter: Rc<RefCell<SearchFilter>>,
    recent_queries: Rc<RefCell<Vec<String>>>,
    cmd_tx: async_channel::Sender<UiCommand>,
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

        let heading = gtk4::Label::new(Some(s.nav_search));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        root.append(&heading);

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
        scroll.set_child(Some(&results_box));
        root.append(&scroll);

        let recent_queries = Rc::new(RefCell::new(Vec::<String>::new()));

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

        let debounce_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let tx = cmd_tx.clone();
        let sug_c = suggestions_box.clone();
        let res_c = results_box.clone();
        let rq_c = recent_queries.clone();
        let entry_ref = entry.clone();
        let cf_c = current_filter.clone();
        entry.connect_search_changed(move |e| {
            if let Some(id) = debounce_source.borrow_mut().take() {
                id.remove();
            }
            let text = e.text().to_string();
            if text.trim().is_empty() {
                // Immediately reset stale suggestions & results when cleared
                while let Some(c) = sug_c.first_child() {
                    sug_c.remove(&c);
                }
                render_recent_or_prompt(&res_c, &rq_c.borrow(), lang, &entry_ref, &cf_c, &tx);
                return;
            }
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

        let page = Self {
            root,
            heading,
            entry,
            suggestions_box,
            results_box,
            filter_buttons,
            current_filter,
            recent_queries,
            cmd_tx,
        };
        page.set_recent_searches(Vec::new(), lang);
        page
    }

    pub fn set_recent_searches(&self, recent: Vec<String>, lang: Lang) {
        *self.recent_queries.borrow_mut() = recent.clone();
        if self.entry.text().trim().is_empty() {
            render_recent_or_prompt(
                &self.results_box,
                &recent,
                lang,
                &self.entry,
                &self.current_filter,
                &self.cmd_tx,
            );
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.heading.set_text(s.nav_search);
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
        if self.entry.text().trim().is_empty() {
            render_recent_or_prompt(
                &self.results_box,
                &self.recent_queries.borrow(),
                lang,
                &self.entry,
                &self.current_filter,
                &self.cmd_tx,
            );
        }
    }

    pub fn set_loading(&self) {
        self.clear_results();
        let sp = gtk4::Spinner::new();
        sp.set_size_request(28, 28);
        sp.set_halign(gtk4::Align::Center);
        sp.set_margin_top(48);
        sp.start();
        self.results_box.append(&sp);
    }

    pub fn set_error(&self, lang: Lang) {
        self.clear_results();
        let lbl = gtk4::Label::new(Some(strings(lang).search_error));
        lbl.add_css_class("notava-card-sub");
        lbl.set_margin_top(48);
        self.results_box.append(&lbl);
    }

    pub fn render_suggestions(&self, sug: &SearchSuggestions) {
        while let Some(c) = self.suggestions_box.first_child() {
            self.suggestions_box.remove(&c);
        }
        for q in sug.queries.iter().take(6) {
            let btn = gtk4::Button::with_label(q);
            btn.add_css_class("notava-chip");
            let entry_c = self.entry.clone();
            let cf = self.current_filter.clone();
            let tx = self.cmd_tx.clone();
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

    pub fn render_results(
        &self,
        hits: &[SearchHit],
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        lang: Lang,
    ) {
        let s = strings(lang);
        self.clear_results();
        if hits.is_empty() {
            let lbl = gtk4::Label::new(Some(s.search_no_results));
            lbl.add_css_class("notava-card-sub");
            lbl.set_margin_top(48);
            self.results_box.append(&lbl);
            return;
        }
        for hit in hits {
            match hit {
                SearchHit::Track(song) => {
                    let row = gtk4::Button::new();
                    row.add_css_class("flat");
                    row.add_css_class("notava-track-row");
                    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
                    inner.set_margin_start(4);
                    inner.set_margin_end(4);
                    let art_frame = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                    art_frame.set_size_request(48, 48);
                    art_frame.set_halign(gtk4::Align::Center);
                    art_frame.set_valign(gtk4::Align::Center);
                    art_frame.append(&art_widget(
                        rt,
                        artwork,
                        song.thumbnail_url.clone(),
                        48,
                        "notava-art-row",
                    ));
                    inner.append(&art_frame);

                    let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                    meta.set_hexpand(true);
                    meta.set_valign(gtk4::Align::Center);
                    let t = gtk4::Label::new(Some(&song.title));
                    t.add_css_class("notava-track-title");
                    t.set_halign(gtk4::Align::Start);
                    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let sub_text = if let Some(ref dur) = song.duration_text {
                        format!("{} • {dur}", song.artist)
                    } else {
                        song.artist.clone()
                    };
                    let sub = gtk4::Label::new(Some(&sub_text));
                    sub.add_css_class("notava-track-sub");
                    sub.set_halign(gtk4::Align::Start);
                    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    meta.append(&t);
                    meta.append(&sub);
                    inner.append(&meta);
                    row.set_child(Some(&inner));

                    let song_c = song.clone();
                    let tx = self.cmd_tx.clone();
                    row.connect_clicked(move |_| {
                        let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(song_c.clone()));
                    });
                    attach_song_context_menu(&row, song.clone(), lang, self.cmd_tx.clone());
                    self.results_box.append(&row);
                }
                SearchHit::Browse {
                    browse_id,
                    title,
                    subtitle,
                    thumbnail_url,
                    kind,
                } => {
                    let row = gtk4::Button::new();
                    row.add_css_class("flat");
                    row.add_css_class("notava-track-row");
                    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
                    inner.set_margin_start(4);
                    inner.set_margin_end(4);
                    let art_frame = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                    art_frame.set_size_request(48, 48);
                    art_frame.set_halign(gtk4::Align::Center);
                    art_frame.set_valign(gtk4::Align::Center);
                    art_frame.append(&art_widget(
                        rt,
                        artwork,
                        thumbnail_url.clone(),
                        48,
                        "notava-art-row",
                    ));
                    inner.append(&art_frame);

                    let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                    meta.set_hexpand(true);
                    meta.set_valign(gtk4::Align::Center);
                    let t = gtk4::Label::new(Some(title));
                    t.add_css_class("notava-track-title");
                    t.set_halign(gtk4::Align::Start);
                    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let k_label = match kind {
                        BrowseKind::Artist => s.artist_label,
                        BrowseKind::Album => s.album_label,
                        BrowseKind::Playlist => s.playlist_label,
                        BrowseKind::Other => "",
                    };
                    let sub_s = if subtitle.is_empty() {
                        k_label.to_string()
                    } else {
                        subtitle.clone()
                    };
                    let sub = gtk4::Label::new(Some(&sub_s));
                    sub.add_css_class("notava-track-sub");
                    sub.set_halign(gtk4::Align::Start);
                    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    meta.append(&t);
                    meta.append(&sub);
                    inner.append(&meta);
                    row.set_child(Some(&inner));

                    let bid = browse_id.clone();
                    let k = *kind;
                    let tx = self.cmd_tx.clone();
                    row.connect_clicked(move |_| {
                        if k == BrowseKind::Artist || bid.starts_with("UC") {
                            let _ = tx.send_blocking(UiCommand::OpenArtist(bid.clone()));
                        } else {
                            let _ = tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(bid.clone()));
                        }
                    });
                    self.results_box.append(&row);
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

fn render_recent_or_prompt(
    results_box: &gtk4::Box,
    recent: &[String],
    lang: Lang,
    entry: &gtk4::SearchEntry,
    current_filter: &Rc<RefCell<SearchFilter>>,
    cmd_tx: &async_channel::Sender<UiCommand>,
) {
    while let Some(c) = results_box.first_child() {
        results_box.remove(&c);
    }
    let s = strings(lang);
    if recent.is_empty() {
        let prompt = gtk4::Label::new(Some(s.search_empty_prompt));
        prompt.add_css_class("notava-card-sub");
        prompt.set_margin_top(48);
        results_box.append(&prompt);
        return;
    }

    let hdr = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    hdr.set_margin_top(12);
    let title = gtk4::Label::new(Some(s.recent_searches));
    title.add_css_class("notava-shelf-title");
    title.set_halign(gtk4::Align::Start);
    title.set_hexpand(true);
    let clear_btn = gtk4::Button::with_label(s.clear_history);
    clear_btn.add_css_class("flat");
    let tx = cmd_tx.clone();
    clear_btn.connect_clicked(move |_| {
        let _ = tx.send_blocking(UiCommand::ClearSearchHistory);
    });
    hdr.append(&title);
    hdr.append(&clear_btn);
    results_box.append(&hdr);

    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(8);
    flow.set_row_spacing(8);
    flow.set_margin_top(6);
    for q in recent.iter().take(12) {
        let btn = gtk4::Button::with_label(q);
        btn.add_css_class("notava-chip");
        let e = entry.clone();
        let cf = current_filter.clone();
        let tx = cmd_tx.clone();
        let query = q.clone();
        btn.connect_clicked(move |_| {
            e.set_text(&query);
            let _ = tx.send_blocking(UiCommand::Search {
                query: query.clone(),
                filter: *cf.borrow(),
            });
        });
        flow.insert(&btn, -1);
    }
    results_box.append(&flow);
}
