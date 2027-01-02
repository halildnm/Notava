use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::attach_song_context_menu;
use crate::ui::pages::detail::build_track_row;
use crate::ui::pages::home::build_shelf_card;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_core::{strings, Lang, LibrarySnapshot, ShelfItem, Song};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibTab {
    Liked,
    Playlists,
    Albums,
    Artists,
    Downloads,
    Local,
    History,
}

#[derive(Clone)]
pub struct LibraryPage {
    pub root: gtk4::Box,
    heading: gtk4::Label,
    new_pl_btn: gtk4::Button,
    scan_btn: gtk4::Button,
    content: gtk4::Box,
    tab_buttons: Vec<(LibTab, gtk4::Button)>,
    active_tab: Rc<Cell<LibTab>>,
    snapshot: Rc<RefCell<LibrarySnapshot>>,
    lang_cell: Rc<Cell<Lang>>,
}

impl LibraryPage {
    pub fn new(cmd_tx: async_channel::Sender<UiCommand>, lang: Lang) -> Self {
        let lang_cell = Rc::new(Cell::new(lang));
        let s = strings(lang);
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        root.set_vexpand(true);
        root.set_hexpand(true);
        root.set_margin_start(24);
        root.set_margin_end(24);
        root.set_margin_top(16);

        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let heading = gtk4::Label::new(Some(s.nav_library));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        heading.set_hexpand(true);
        top.append(&heading);

        let scan_btn = gtk4::Button::with_label(s.lib_scan_local);
        scan_btn.add_css_class("notava-chip");
        let tx = cmd_tx.clone();
        scan_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::ScanLocalMusic);
        });
        top.append(&scan_btn);

        let new_pl_btn = gtk4::Button::with_label(&format!("+ {}", s.lib_new_playlist));
        new_pl_btn.add_css_class("notava-accent-btn");
        let tx = cmd_tx.clone();
        let lc_dlg = lang_cell.clone();
        new_pl_btn.connect_clicked(move |b| {
            let parent = b.root().and_downcast::<gtk4::Window>();
            show_create_playlist_dialog(parent.as_ref(), &tx, lc_dlg.get());
        });
        top.append(&new_pl_btn);
        root.append(&top);

        let tabs_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .build();
        let tabs_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let defs = [
            (LibTab::Liked, s.lib_liked),
            (LibTab::Playlists, s.lib_playlists),
            (LibTab::Albums, s.lib_albums),
            (LibTab::Artists, s.lib_artists),
            (LibTab::Downloads, s.lib_downloads),
            (LibTab::Local, s.lib_local),
            (LibTab::History, s.lib_history),
        ];
        let active_tab = Rc::new(Cell::new(LibTab::Liked));
        let mut tab_buttons = Vec::new();
        for (tab, label) in defs {
            let btn = gtk4::Button::with_label(label);
            btn.add_css_class("notava-chip");
            if tab == LibTab::Liked {
                btn.add_css_class("notava-chip-active");
            }
            tabs_row.append(&btn);
            tab_buttons.push((tab, btn));
        }
        tabs_scroll.set_child(Some(&tabs_row));
        root.append(&tabs_scroll);

        let scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content.set_margin_bottom(28);
        scroll.set_child(Some(&content));
        root.append(&scroll);

        let snapshot = Rc::new(RefCell::new(LibrarySnapshot::default()));
        Self {
            root,
            heading,
            new_pl_btn,
            scan_btn,
            content,
            tab_buttons,
            active_tab,
            snapshot,
            lang_cell,
        }
    }

    pub fn bind_tab_clicks(
        &self,
        rt: tokio::runtime::Handle,
        artwork: ArtworkLoader,
        cmd_tx: async_channel::Sender<UiCommand>,
        lang_cell: Rc<Cell<Lang>>,
    ) {
        let btns = self.tab_buttons.clone();
        for (tab, btn) in &self.tab_buttons {
            let t = *tab;
            let page = self.clone();
            let rt = rt.clone();
            let art = artwork.clone();
            let tx = cmd_tx.clone();
            let lc = lang_cell.clone();
            let all_btns = btns.clone();
            btn.connect_clicked(move |_| {
                page.active_tab.set(t);
                for (bt, b) in &all_btns {
                    if *bt == t {
                        b.add_css_class("notava-chip-active");
                    } else {
                        b.remove_css_class("notava-chip-active");
                    }
                }
                page.redraw(&rt, &art, &tx, lc.get());
            });
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        self.lang_cell.set(lang);
        let s = strings(lang);
        self.heading.set_text(s.nav_library);
        self.scan_btn.set_label(s.lib_scan_local);
        self.new_pl_btn
            .set_label(&format!("+ {}", s.lib_new_playlist));
        let labels = [
            s.lib_liked,
            s.lib_playlists,
            s.lib_albums,
            s.lib_artists,
            s.lib_downloads,
            s.lib_local,
            s.lib_history,
        ];
        for ((_, btn), lbl) in self.tab_buttons.iter().zip(labels) {
            btn.set_label(lbl);
        }
    }

    pub fn render(
        &self,
        snap: LibrarySnapshot,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        *self.snapshot.borrow_mut() = snap;
        self.redraw(rt, artwork, cmd_tx, lang);
    }

    fn redraw(
        &self,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        while let Some(c) = self.content.first_child() {
            self.content.remove(&c);
        }
        let snap = self.snapshot.borrow();

        if !snap.signed_in
            && matches!(
                self.active_tab.get(),
                LibTab::Liked | LibTab::Playlists | LibTab::Albums | LibTab::Artists
            )
        {
            let banner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
            banner.add_css_class("notava-surface-card");
            let lbl = gtk4::Label::new(Some(s.lib_sign_in_prompt));
            lbl.set_wrap(true);
            lbl.set_hexpand(true);
            lbl.set_halign(gtk4::Align::Start);
            let signin_btn = gtk4::Button::with_label(s.settings_google_signin);
            signin_btn.add_css_class("notava-accent-btn");
            signin_btn.set_valign(gtk4::Align::Center);
            let tx = cmd_tx.clone();
            signin_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::AccountStartBrowserLogin);
            });
            banner.append(&lbl);
            banner.append(&signin_btn);
            self.content.append(&banner);
        }

        match self.active_tab.get() {
            LibTab::Liked => {
                render_song_list(&self.content, &snap.liked_songs, rt, artwork, cmd_tx, lang)
            }
            LibTab::History => {
                let mut combined = snap.yt_history.clone();
                for song in &snap.local_history {
                    if !combined.iter().any(|x| x.video_id == song.video_id) {
                        combined.push(song.clone());
                    }
                }
                render_song_list(&self.content, &combined, rt, artwork, cmd_tx, lang);
            }
            LibTab::Downloads => {
                let songs: Vec<Song> = snap.downloads.iter().map(|d| d.song.clone()).collect();
                render_song_list(&self.content, &songs, rt, artwork, cmd_tx, lang);
            }
            LibTab::Local => {
                render_song_list(&self.content, &snap.local_tracks, rt, artwork, cmd_tx, lang)
            }
            LibTab::Playlists => {
                for pl in &snap.local_playlists {
                    let row = gtk4::Button::new();
                    row.add_css_class("flat");
                    row.add_css_class("notava-track-row");
                    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
                    let icon = gtk4::Image::from_icon_name("notava-library-symbolic");
                    icon.set_pixel_size(24);
                    inner.append(&icon);
                    let meta = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                    meta.set_hexpand(true);
                    let t = gtk4::Label::new(Some(&pl.title));
                    t.add_css_class("notava-track-title");
                    t.set_halign(gtk4::Align::Start);
                    let sub = gtk4::Label::new(Some(&format!("{} · {}", pl.track_count, s.tracks)));
                    sub.add_css_class("notava-track-sub");
                    sub.set_halign(gtk4::Align::Start);
                    meta.append(&t);
                    meta.append(&sub);
                    inner.append(&meta);
                    row.set_child(Some(&inner));
                    let pid = pl.id.clone();
                    let tx = cmd_tx.clone();
                    row.connect_clicked(move |_| {
                        let _ = tx.send_blocking(UiCommand::OpenLocalPlaylist(pid.clone()));
                    });
                    self.content.append(&row);
                }
                render_item_grid(
                    &self.content,
                    &snap.yt_playlists,
                    rt,
                    artwork,
                    cmd_tx,
                    lang,
                    snap.local_playlists.is_empty(),
                );
            }
            LibTab::Albums => render_item_grid(
                &self.content,
                &snap.yt_albums,
                rt,
                artwork,
                cmd_tx,
                lang,
                true,
            ),
            LibTab::Artists => render_item_grid(
                &self.content,
                &snap.yt_artists,
                rt,
                artwork,
                cmd_tx,
                lang,
                true,
            ),
        }
    }
}

fn render_song_list(
    box_v: &gtk4::Box,
    songs: &[Song],
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    if songs.is_empty() {
        let lbl = gtk4::Label::new(Some(s.lib_empty));
        lbl.add_css_class("notava-card-sub");
        lbl.set_margin_top(48);
        box_v.append(&lbl);
        return;
    }
    for (idx, song) in songs.iter().enumerate() {
        let row = build_track_row(idx, song, songs, rt, artwork, cmd_tx, lang);
        attach_song_context_menu(&row, song.clone(), lang, cmd_tx.clone());
        box_v.append(&row);
    }
}

fn render_item_grid(
    box_v: &gtk4::Box,
    items: &[ShelfItem],
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
    show_empty: bool,
) {
    if items.is_empty() {
        if show_empty {
            let lbl = gtk4::Label::new(Some(strings(lang).lib_empty));
            lbl.add_css_class("notava-card-sub");
            lbl.set_margin_top(48);
            box_v.append(&lbl);
        }
        return;
    }
    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(14);
    flow.set_row_spacing(14);
    flow.set_min_children_per_line(2);
    flow.set_max_children_per_line(6);
    for item in items {
        flow.insert(&build_shelf_card(item, rt, artwork, cmd_tx), -1);
    }
    box_v.append(&flow);
}

fn show_create_playlist_dialog(
    parent: Option<&gtk4::Window>,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let dialog = adw::AlertDialog::new(Some(s.lib_create_playlist_title), None);
    let entry = gtk4::Entry::new();
    entry.set_placeholder_text(Some(s.lib_playlist_name));
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", s.cancel_btn);
    dialog.add_response("create", s.lib_create_btn);
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    let tx = cmd_tx.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "create" {
            let name = entry.text().trim().to_string();
            if !name.is_empty() {
                let _ = tx.send_blocking(UiCommand::CreatePlaylist(name));
            }
        }
    });
    if let Some(win) = parent {
        dialog.present(Some(win));
    }
}
