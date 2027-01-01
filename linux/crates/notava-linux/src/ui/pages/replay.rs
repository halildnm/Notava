use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::mesh_gradient::{MeshGradientWidget, MeshPalette};
use crate::ui::pages::detail::build_track_row;
use gtk4::prelude::*;
use notava_core::{strings, Lang, ReplayStats, Song};

#[derive(Clone)]
pub struct ReplayPage {
    pub root: gtk4::ScrolledWindow,
    content: gtk4::Box,
    heading: gtk4::Label,
}

impl ReplayPage {
    pub fn new(lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 20);
        content.set_margin_start(28);
        content.set_margin_end(28);
        content.set_margin_top(18);
        content.set_margin_bottom(32);

        let heading = gtk4::Label::new(Some(s.replay_title));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        content.append(&heading);

        root.set_child(Some(&content));
        Self {
            root,
            content,
            heading,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        self.heading.set_text(strings(lang).replay_title);
    }

    pub fn render(
        &self,
        stats: &ReplayStats,
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        while let Some(c) = self.content.first_child() {
            self.content.remove(&c);
        }
        self.heading.set_text(s.replay_title);
        self.content.append(&self.heading);

        // Hero card with animated MeshGradient backdrop matching mobile ReplayCard
        let hero_overlay = gtk4::Overlay::new();
        hero_overlay.add_css_class("notava-replay-hero");
        hero_overlay.set_overflow(gtk4::Overflow::Hidden);
        hero_overlay.set_vexpand(false);
        hero_overlay.set_size_request(-1, 180);
        let mesh = MeshGradientWidget::new(MeshPalette::default());
        mesh.widget.set_vexpand(false);
        mesh.widget.set_size_request(-1, 180);
        hero_overlay.set_child(Some(&mesh.widget));

        let hero_inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 32);
        hero_inner.set_margin_start(28);
        hero_inner.set_margin_end(28);
        hero_inner.set_margin_top(24);
        hero_inner.set_margin_bottom(24);
        hero_inner.set_valign(gtk4::Align::Center);

        let add_stat = |label: &str, value: String| {
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
            let v = gtk4::Label::new(Some(&value));
            v.add_css_class("notava-replay-stat-value");
            v.set_halign(gtk4::Align::Start);
            let l = gtk4::Label::new(Some(label));
            l.add_css_class("notava-replay-stat-label");
            l.set_halign(gtk4::Align::Start);
            col.append(&v);
            col.append(&l);
            hero_inner.append(&col);
        };
        add_stat(s.replay_minutes, format!("{}", stats.total_seconds / 60));
        add_stat(s.replay_plays, format!("{}", stats.total_plays));
        if let Some((top_artist, _, _)) = stats.top_artists.first() {
            add_stat(s.replay_top_artist, top_artist.clone());
        }
        hero_overlay.add_overlay(&hero_inner);
        self.content.append(&hero_overlay);

        if stats.top_songs.is_empty() {
            let lbl = gtk4::Label::new(Some(s.replay_empty));
            lbl.add_css_class("notava-card-sub");
            lbl.set_wrap(true);
            lbl.set_margin_top(24);
            self.content.append(&lbl);
            return;
        }

        let top_songs: Vec<Song> = stats.top_songs.iter().map(|(sg, _)| sg.clone()).collect();
        let hdr = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let h_songs = gtk4::Label::new(Some(s.replay_top_songs));
        h_songs.add_css_class("notava-shelf-title");
        h_songs.set_hexpand(true);
        h_songs.set_halign(gtk4::Align::Start);
        let play_btn = gtk4::Button::with_label(s.play_all);
        play_btn.add_css_class("notava-accent-btn");
        let songs_c = top_songs.clone();
        let tx = cmd_tx.clone();
        play_btn.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::PlayTracks {
                songs: songs_c.clone(),
                start_index: 0,
            });
        });
        hdr.append(&h_songs);
        hdr.append(&play_btn);
        self.content.append(&hdr);

        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        for (idx, (song, _count)) in stats.top_songs.iter().enumerate() {
            list.append(&build_track_row(
                idx, song, &top_songs, rt, artwork, cmd_tx, lang,
            ));
        }
        self.content.append(&list);

        if !stats.top_artists.is_empty() {
            let h_art = gtk4::Label::new(Some(s.replay_top_artists));
            h_art.add_css_class("notava-shelf-title");
            h_art.set_halign(gtk4::Align::Start);
            self.content.append(&h_art);

            let flow = gtk4::FlowBox::new();
            flow.set_selection_mode(gtk4::SelectionMode::None);
            flow.set_column_spacing(10);
            flow.set_row_spacing(10);
            for (idx, (name, aid, count)) in stats.top_artists.iter().enumerate() {
                let b = gtk4::Button::with_label(&format!("#{} {} ({})", idx + 1, name, count));
                b.add_css_class("notava-chip");
                if let Some(id) = aid.clone() {
                    let tx = cmd_tx.clone();
                    b.connect_clicked(move |_| {
                        let _ = tx.send_blocking(UiCommand::OpenArtist(id.clone()));
                    });
                }
                flow.insert(&b, -1);
            }
            self.content.append(&flow);
        }
    }
}
