use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::art_widget;
use gtk4::prelude::*;
use notava_core::{strings, HomeFeed, Lang, ShelfItem};

#[derive(Clone)]
pub struct HomePage {
    pub root: gtk4::Box,
    content: gtk4::Box,
    chips_box: gtk4::Box,
    status_label: gtk4::Label,
    retry_btn: gtk4::Button,
    spinner: gtk4::Spinner,
}

impl HomePage {
    pub fn new(cmd_tx: async_channel::Sender<UiCommand>, lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        root.set_vexpand(true);
        root.set_hexpand(true);

        let chips_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .build();
        let chips_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        chips_box.set_margin_start(24);
        chips_box.set_margin_end(24);
        chips_box.set_margin_top(16);
        chips_box.set_margin_bottom(4);
        chips_scroll.set_child(Some(&chips_box));
        root.append(&chips_scroll);

        let scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 26);
        content.set_margin_start(24);
        content.set_margin_end(24);
        content.set_margin_bottom(28);
        content.set_margin_top(4);

        let status_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        status_box.set_halign(gtk4::Align::Center);
        status_box.set_valign(gtk4::Align::Center);
        status_box.set_vexpand(true);

        let spinner = gtk4::Spinner::new();
        spinner.set_size_request(32, 32);
        let status_label = gtk4::Label::new(Some(s.home_loading));
        status_label.add_css_class("notava-dim-label");
        let retry_btn = gtk4::Button::with_label(s.retry);
        retry_btn.set_halign(gtk4::Align::Center);
        retry_btn.set_visible(false);
        let tx = cmd_tx.clone();
        retry_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::LoadHome { params: None });
        });
        status_box.append(&spinner);
        status_box.append(&status_label);
        status_box.append(&retry_btn);
        content.append(&status_box);

        scroll.set_child(Some(&content));
        root.append(&scroll);

        Self {
            root,
            content,
            chips_box,
            status_label,
            retry_btn,
            spinner,
        }
    }

    pub fn set_loading(&self, lang: Lang) {
        let s = strings(lang);
        self.clear_content();
        self.spinner.set_visible(true);
        self.spinner.start();
        self.status_label.set_text(s.home_loading);
        self.retry_btn.set_visible(false);
        let box_v = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        box_v.set_halign(gtk4::Align::Center);
        box_v.set_margin_top(90);
        box_v.append(&self.spinner);
        box_v.append(&self.status_label);
        box_v.append(&self.retry_btn);
        self.content.append(&box_v);
    }

    pub fn set_error(&self, lang: Lang) {
        let s = strings(lang);
        self.clear_content();
        self.spinner.stop();
        self.spinner.set_visible(false);
        self.status_label.set_text(s.home_error);
        self.retry_btn.set_label(s.retry);
        self.retry_btn.set_visible(true);
        let box_v = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        box_v.set_halign(gtk4::Align::Center);
        box_v.set_margin_top(90);
        box_v.append(&self.status_label);
        box_v.append(&self.retry_btn);
        self.content.append(&box_v);
    }

    pub fn render_feed(
        &self,
        feed: &HomeFeed,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
        active_chip: Option<&str>,
    ) {
        let s = strings(lang);
        self.spinner.stop();
        while let Some(child) = self.chips_box.first_child() {
            self.chips_box.remove(&child);
        }
        for chip in &feed.chips {
            let btn = gtk4::Button::with_label(&chip.title);
            btn.add_css_class("notava-chip");
            if active_chip == chip.params.as_deref() {
                btn.add_css_class("notava-chip-active");
            }
            let tx = cmd_tx.clone();
            let params = chip.params.clone();
            btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::LoadHome {
                    params: params.clone(),
                });
            });
            self.chips_box.append(&btn);
        }

        self.clear_content();
        if feed.shelves.is_empty() {
            let lbl = gtk4::Label::new(Some(s.home_empty));
            lbl.add_css_class("notava-dim-label");
            lbl.set_margin_top(90);
            self.content.append(&lbl);
            return;
        }

        for shelf in &feed.shelves {
            let shelf_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
            let title = gtk4::Label::new(Some(&shelf.title));
            title.add_css_class("notava-shelf-title");
            title.set_halign(gtk4::Align::Start);
            shelf_box.append(&title);

            let row_scroll = gtk4::ScrolledWindow::builder()
                .hscrollbar_policy(gtk4::PolicyType::Automatic)
                .vscrollbar_policy(gtk4::PolicyType::Never)
                .build();
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
            for item in &shelf.items {
                row.append(&build_shelf_card(item, rt, artwork, cmd_tx));
            }
            row_scroll.set_child(Some(&row));
            shelf_box.append(&row_scroll);
            self.content.append(&shelf_box);
        }
    }

    fn clear_content(&self) {
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
        }
    }
}

pub fn build_shelf_card(
    item: &ShelfItem,
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    cmd_tx: &async_channel::Sender<UiCommand>,
) -> gtk4::Button {
    let card = gtk4::Button::new();
    card.add_css_class("flat");
    card.add_css_class("notava-card");

    let inner = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    inner.set_size_request(164, -1);

    let art_w = if item.is_video { 220 } else { 164 };
    let art = art_widget(
        rt,
        artwork,
        item.thumbnail_url.clone(),
        164,
        "notava-art-rounded",
    );
    art.set_size_request(art_w, 164);
    inner.append(&art);

    let title = gtk4::Label::new(Some(&item.title));
    title.add_css_class("notava-card-title");
    title.set_halign(gtk4::Align::Start);
    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    title.set_max_width_chars(20);
    inner.append(&title);

    if !item.subtitle.is_empty() {
        let sub = gtk4::Label::new(Some(&item.subtitle));
        sub.add_css_class("notava-card-sub");
        sub.set_halign(gtk4::Align::Start);
        sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        sub.set_max_width_chars(22);
        inner.append(&sub);
    }

    card.set_child(Some(&inner));

    let item_clone = item.clone();
    let tx = cmd_tx.clone();
    card.connect_clicked(move |_| {
        if let Some(ref bid) = item_clone.browse_id {
            if bid.starts_with("UC") {
                let _ = tx.send_blocking(UiCommand::OpenArtist(bid.clone()));
            } else {
                let _ = tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(bid.clone()));
            }
        } else if let Some(song) = item_clone.clone().into_song() {
            let _ = tx.send_blocking(UiCommand::PlaySongWithRadio(song));
        }
    });
    card
}
