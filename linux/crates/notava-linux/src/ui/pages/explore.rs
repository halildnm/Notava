use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use crate::ui::helpers::forward_vertical_scroll;
use crate::ui::pages::home::build_shelf_card;
use gtk4::prelude::*;
use notava_core::{strings, HomeFeed, Lang, MoodGenreTile};

#[derive(Clone)]
pub struct ExplorePage {
    pub root: gtk4::ScrolledWindow,
    content: gtk4::Box,
    heading: gtk4::Label,
}

impl ExplorePage {
    pub fn new(lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 24);
        content.set_margin_start(24);
        content.set_margin_end(24);
        content.set_margin_top(18);
        content.set_margin_bottom(28);

        let heading = gtk4::Label::new(Some(s.explore_title));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        content.append(&heading);

        let sp = gtk4::Spinner::new();
        sp.set_size_request(32, 32);
        sp.set_halign(gtk4::Align::Center);
        sp.set_margin_top(60);
        sp.start();
        content.append(&sp);

        root.set_child(Some(&content));
        Self {
            root,
            content,
            heading,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        self.heading.set_text(strings(lang).explore_title);
    }

    pub fn render(
        &self,
        feed: &HomeFeed,
        moods: &[MoodGenreTile],
        rt: &tokio::runtime::Handle,
        artwork: &ArtworkLoader,
        cmd_tx: &async_channel::Sender<UiCommand>,
        lang: Lang,
    ) {
        let s = strings(lang);
        while let Some(c) = self.content.first_child() {
            self.content.remove(&c);
        }
        self.heading.set_text(s.explore_title);
        self.content.append(&self.heading);

        if !moods.is_empty() {
            let m_title = gtk4::Label::new(Some(s.moods_and_genres));
            m_title.add_css_class("notava-shelf-title");
            m_title.set_halign(gtk4::Align::Start);
            self.content.append(&m_title);

            let flow = gtk4::FlowBox::new();
            flow.set_selection_mode(gtk4::SelectionMode::None);
            flow.set_column_spacing(10);
            flow.set_row_spacing(10);
            flow.set_max_children_per_line(6);
            flow.set_min_children_per_line(2);

            for tile in moods.iter().take(24) {
                let btn = gtk4::Button::new();
                btn.add_css_class("flat");
                btn.add_css_class("notava-mood-tile");
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
                let stripe = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                stripe.set_size_request(5, 22);
                let provider = gtk4::CssProvider::new();
                provider.load_from_string(&format!(
                    ".mood-stripe {{ background-color: {}; border-radius: 3px; }}",
                    tile.stripe_color_hex
                ));
                stripe.add_css_class("mood-stripe");
                #[allow(deprecated)]
                stripe
                    .style_context()
                    .add_provider(&provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
                let lbl = gtk4::Label::new(Some(&tile.title));
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                row.append(&stripe);
                row.append(&lbl);
                btn.set_child(Some(&row));

                let tx = cmd_tx.clone();
                let bid = tile.browse_id.clone();
                let params = tile.params.clone();
                btn.connect_clicked(move |_| {
                    let _ = tx.send_blocking(UiCommand::OpenMoodBrowse {
                        browse_id: bid.clone(),
                        params: params.clone(),
                    });
                });
                flow.insert(&btn, -1);
            }
            self.content.append(&flow);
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
            forward_vertical_scroll(&row_scroll, &self.root);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
            for item in &shelf.items {
                row.append(&build_shelf_card(item, rt, artwork, cmd_tx));
            }
            row_scroll.set_child(Some(&row));
            shelf_box.append(&row_scroll);
            self.content.append(&shelf_box);
        }
    }
}
