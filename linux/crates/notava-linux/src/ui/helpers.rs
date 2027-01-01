use crate::app::UiCommand;
use crate::ui::artwork::ArtworkLoader;
use gtk4::glib;
use gtk4::prelude::*;
use notava_core::{strings, Lang, Song};

pub fn format_time(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".into();
    }
    let total = secs.round() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m}:{s:02}")
}

/// Loads `url` asynchronously and applies it to `picture`.
pub fn load_picture(
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    picture: &gtk4::Picture,
    url: Option<String>,
) {
    let Some(u) = url else {
        picture.set_paintable(Option::<&gtk4::gdk::Texture>::None);
        return;
    };
    let weak = picture.downgrade();
    let loader = artwork.clone();
    let (tx, rx) = async_channel::bounded(1);
    rt.spawn(async move {
        let tex = loader.load_texture(&u).await;
        let _ = tx.send(tex).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some(tex)) = rx.recv().await {
            if let Some(pic) = weak.upgrade() {
                pic.set_paintable(Some(&tex));
            }
        }
    });
}

/// Builds a compact rounded square artwork widget.
pub fn art_widget(
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    url: Option<String>,
    size: i32,
    css_class: &str,
) -> gtk4::Picture {
    let pic = gtk4::Picture::new();
    pic.set_content_fit(gtk4::ContentFit::Cover);
    pic.set_size_request(size, size);
    pic.set_halign(gtk4::Align::Center);
    pic.set_valign(gtk4::Align::Center);
    pic.add_css_class(css_class);
    pic.set_overflow(gtk4::Overflow::Hidden);
    load_picture(rt, artwork, &pic, url);
    pic
}

/// Right-click context menu popover for any song row.
pub fn attach_song_context_menu(
    widget: &impl IsA<gtk4::Widget>,
    song: Song,
    lang: Lang,
    cmd_tx: async_channel::Sender<UiCommand>,
) {
    let s = strings(lang);
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    let parent_weak = widget.as_ref().downgrade();
    gesture.connect_pressed(move |_, _n, x, y| {
        let Some(parent) = parent_weak.upgrade() else {
            return;
        };
        let pop = gtk4::Popover::new();
        pop.set_parent(&parent);
        pop.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        list.set_margin_top(6);
        list.set_margin_bottom(6);
        list.set_margin_start(6);
        list.set_margin_end(6);

        let add_btn = |label: &str,
                       cmd: UiCommand,
                       pop_c: &gtk4::Popover,
                       tx: &async_channel::Sender<UiCommand>| {
            let b = gtk4::Button::with_label(label);
            b.add_css_class("flat");
            b.set_halign(gtk4::Align::Fill);
            let p = pop_c.clone();
            let t = tx.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                let _ = t.send_blocking(cmd.clone());
            });
            list.append(&b);
        };

        add_btn(
            s.play_next,
            UiCommand::PlayNext(song.clone()),
            &pop,
            &cmd_tx,
        );
        add_btn(
            s.add_to_queue,
            UiCommand::AddToQueue(song.clone()),
            &pop,
            &cmd_tx,
        );
        if let Some(ref aid) = song.album_id {
            add_btn(
                s.open_album,
                UiCommand::OpenAlbumOrPlaylist(aid.clone()),
                &pop,
                &cmd_tx,
            );
        }
        if let Some(ref arid) = song.artist_id {
            add_btn(
                s.open_artist,
                UiCommand::OpenArtist(arid.clone()),
                &pop,
                &cmd_tx,
            );
        }
        pop.set_child(Some(&list));
        pop.popup();
    });
    widget.add_controller(gesture);
}
