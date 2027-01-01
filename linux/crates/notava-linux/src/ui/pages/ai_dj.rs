use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::pages::detail::build_track_row;
use gtk4::prelude::*;
use notava_ai::AiDjResult;
use notava_core::{strings, Lang, Song};

const MOOD_CHIPS_TR: &[&str] = &[
    "Odaklanma",
    "Gece Sürüşü",
    "Antrenman",
    "Sakin Akşam",
    "Türkçe Indie",
    "Melankolik",
];
const MOOD_CHIPS_EN: &[&str] = &[
    "Focus",
    "Late Night Drive",
    "Workout",
    "Chill Evening",
    "Indie Rock",
    "Melancholic",
];

#[derive(Clone)]
pub struct AiDjPage {
    pub root: gtk4::ScrolledWindow,
    heading: gtk4::Label,
    subtitle: gtk4::Label,
    prompt_entry: gtk4::Entry,
    gen_btn: gtk4::Button,
    result_box: gtk4::Box,
    spinner: gtk4::Spinner,
}

impl AiDjPage {
    pub fn new(cmd_tx: async_channel::Sender<UiCommand>, lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
        outer.set_margin_start(28);
        outer.set_margin_end(28);
        outer.set_margin_top(18);
        outer.set_margin_bottom(32);

        let heading = gtk4::Label::new(Some(s.ai_title));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        outer.append(&heading);

        let subtitle = gtk4::Label::new(Some(s.ai_subtitle));
        subtitle.add_css_class("notava-page-subtitle");
        subtitle.set_halign(gtk4::Align::Start);
        subtitle.set_wrap(true);
        outer.append(&subtitle);

        let input_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let prompt_entry = gtk4::Entry::new();
        prompt_entry.set_placeholder_text(Some(s.ai_prompt_placeholder));
        prompt_entry.set_hexpand(true);
        let gen_btn = gtk4::Button::with_label(s.ai_generate);
        gen_btn.add_css_class("notava-accent-btn");
        {
            let pe = prompt_entry.clone();
            let tx = cmd_tx.clone();
            gen_btn.connect_clicked(move |_| {
                let p = pe.text().trim().to_string();
                if !p.is_empty() {
                    let _ = tx.send_blocking(UiCommand::RunAiDj {
                        prompt: p,
                        seed: None,
                    });
                }
            });
            let tx = cmd_tx.clone();
            prompt_entry.connect_activate(move |e| {
                let p = e.text().trim().to_string();
                if !p.is_empty() {
                    let _ = tx.send_blocking(UiCommand::RunAiDj {
                        prompt: p,
                        seed: None,
                    });
                }
            });
        }
        input_row.append(&prompt_entry);
        input_row.append(&gen_btn);
        outer.append(&input_row);

        let chips_flow = gtk4::FlowBox::new();
        chips_flow.set_selection_mode(gtk4::SelectionMode::None);
        chips_flow.set_column_spacing(8);
        chips_flow.set_row_spacing(8);
        let chips = if lang == Lang::Tr {
            MOOD_CHIPS_TR
        } else {
            MOOD_CHIPS_EN
        };
        for mood in chips {
            let b = gtk4::Button::with_label(mood);
            b.add_css_class("notava-chip");
            let pe = prompt_entry.clone();
            let tx = cmd_tx.clone();
            let m = mood.to_string();
            b.connect_clicked(move |_| {
                pe.set_text(&m);
                let _ = tx.send_blocking(UiCommand::RunAiDj {
                    prompt: m.clone(),
                    seed: None,
                });
            });
            chips_flow.insert(&b, -1);
        }
        outer.append(&chips_flow);

        let spinner = gtk4::Spinner::new();
        spinner.set_size_request(28, 28);
        spinner.set_visible(false);
        outer.append(&spinner);

        let result_box = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        outer.append(&result_box);

        root.set_child(Some(&outer));
        Self {
            root,
            heading,
            subtitle,
            prompt_entry,
            gen_btn,
            result_box,
            spinner,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.heading.set_text(s.ai_title);
        self.subtitle.set_text(s.ai_subtitle);
        self.prompt_entry
            .set_placeholder_text(Some(s.ai_prompt_placeholder));
        self.gen_btn.set_label(s.ai_generate);
    }

    pub fn set_loading(&self, lang: Lang) {
        while let Some(c) = self.result_box.first_child() {
            self.result_box.remove(&c);
        }
        self.spinner.set_visible(true);
        self.spinner.start();
        let lbl = gtk4::Label::new(Some(strings(lang).ai_generating));
        lbl.add_css_class("notava-card-sub");
        lbl.set_halign(gtk4::Align::Start);
        self.result_box.append(&lbl);
    }

    pub fn render_result(
        &self,
        plan: &AiDjResult,
        songs: &[Song],
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        self.spinner.stop();
        self.spinner.set_visible(false);
        while let Some(c) = self.result_box.first_child() {
            self.result_box.remove(&c);
        }

        let card = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        card.add_css_class("notava-surface-card");
        let t = gtk4::Label::new(Some(&plan.session_title));
        t.add_css_class("notava-shelf-title");
        t.set_halign(gtk4::Align::Start);
        let note = gtk4::Label::new(Some(&plan.curator_note));
        note.set_wrap(true);
        note.set_halign(gtk4::Align::Start);
        let src = gtk4::Label::new(Some(&plan.source_label));
        src.add_css_class("notava-card-sub");
        src.set_halign(gtk4::Align::Start);
        card.append(&t);
        card.append(&note);
        card.append(&src);

        if !songs.is_empty() {
            let btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
            btns.set_margin_top(6);
            let play = gtk4::Button::with_label(s.play_all);
            play.add_css_class("notava-accent-btn");
            let sc = songs.to_vec();
            let tx = cmd_tx.clone();
            play.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::PlayTracks {
                    songs: sc.clone(),
                    start_index: 0,
                });
            });
            let save = gtk4::Button::with_label(s.ai_save_playlist);
            save.add_css_class("notava-chip");
            let sc2 = songs.to_vec();
            let title_c = plan.session_title.clone();
            let tx = cmd_tx.clone();
            save.connect_clicked(move |b| {
                b.set_sensitive(false);
                let _ = tx.send_blocking(UiCommand::SaveMixAsPlaylist {
                    title: title_c.clone(),
                    songs: sc2.clone(),
                });
            });
            btns.append(&play);
            btns.append(&save);
            card.append(&btns);
        }
        self.result_box.append(&card);

        for (idx, song) in songs.iter().enumerate() {
            self.result_box.append(&build_track_row(
                idx, song, songs, rt, artwork, cmd_tx, lang,
            ));
        }
    }
}
