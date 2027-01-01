use crate::app::UiCommand;
use crate::ui::artwork::{decode_texture_main_thread, ArtworkLoader};
use crate::ui::mesh_gradient::MeshPalette;
use gtk4::glib;
use gtk4::prelude::*;
use notava_core::{strings, Lang, Song};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PIC_GEN: AtomicU64 = AtomicU64::new(1);

pub fn format_time(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".into();
    }
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Loads `url` asynchronously with per-widget generation tracking so rapid track switches
/// never let an older image overwrite a newer one, and decodes `gdk::Texture` on the GTK main thread.
pub fn load_picture(
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    picture: &gtk4::Picture,
    url: Option<String>,
) {
    load_picture_with_palette(rt, artwork, picture, url, |_| {});
}

pub fn load_picture_with_palette(
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    picture: &gtk4::Picture,
    url: Option<String>,
    on_palette: impl FnOnce(MeshPalette) + 'static,
) {
    let gen = NEXT_PIC_GEN.fetch_add(1, Ordering::Relaxed);
    unsafe {
        picture.set_data("notava-pic-gen", gen);
    }

    let Some(u) = url else {
        picture.set_paintable(Option::<&gtk4::gdk::Texture>::None);
        on_palette(MeshPalette::default());
        return;
    };

    if let Some(tex) = artwork.cached_texture(&u) {
        picture.set_paintable(Some(&tex));
        if let Some(p) = artwork.cached_palette(&u) {
            on_palette(p);
            return;
        }
    }

    let weak = picture.downgrade();
    let loader = artwork.clone();
    let loader_bg = loader.clone();
    let url_c = u.clone();
    let (tx, rx) = async_channel::bounded(1);
    rt.spawn(async move {
        let res = loader_bg.fetch_bytes_with_palette(&url_c).await;
        let _ = tx.send(res).await;
    });
    glib::spawn_future_local(async move {
        let res = rx.recv().await.ok().flatten();
        let Some(pic) = weak.upgrade() else {
            return;
        };
        let current_gen = unsafe { pic.data::<u64>("notava-pic-gen").map(|p| *p.as_ref()) };
        if current_gen != Some(gen) {
            return;
        }
        if let Some((bytes, palette)) = res {
            if let Some(tex) = decode_texture_main_thread(bytes) {
                loader.cache_texture(&u, &tex);
                pic.set_paintable(Some(&tex));
            }
            on_palette(palette);
        } else {
            pic.set_paintable(Option::<&gtk4::gdk::Texture>::None);
            on_palette(MeshPalette::default());
        }
    });
}

/// Builds a strictly square rounded artwork frame with `can_shrink(true)` so images never distort layout.
pub fn art_widget(
    rt: &tokio::runtime::Handle,
    artwork: &ArtworkLoader,
    url: Option<String>,
    size: i32,
    css_class: &str,
) -> gtk4::Picture {
    let pic = gtk4::Picture::new();
    pic.set_content_fit(gtk4::ContentFit::Cover);
    pic.set_can_shrink(true);
    pic.set_size_request(size, size);
    pic.set_halign(gtk4::Align::Center);
    pic.set_valign(gtk4::Align::Center);
    pic.add_css_class(css_class);
    pic.set_overflow(gtk4::Overflow::Hidden);
    load_picture(rt, artwork, &pic, url);
    pic
}

/// Attaches a scroll controller to a horizontal shelf `ScrolledWindow` so vertical mouse wheel
/// events bubble up to the parent page vertical scroll adjustment instead of getting swallowed.
pub fn forward_vertical_scroll(
    shelf_scroll: &gtk4::ScrolledWindow,
    parent_scroll: &gtk4::ScrolledWindow,
) {
    let ctrl = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let parent_weak = parent_scroll.downgrade();
    ctrl.connect_scroll(move |_, _dx, dy| {
        if dy.abs() > 0.01 {
            if let Some(p) = parent_weak.upgrade() {
                let adj = p.vadjustment();
                let step = dy * 48.0;
                adj.set_value(
                    (adj.value() + step)
                        .clamp(adj.lower(), (adj.upper() - adj.page_size()).max(0.0)),
                );
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });
    shelf_scroll.add_controller(ctrl);
}

/// Right-click context menu popover for any song row with automatic `unparent()` leak prevention
/// and full actions (Play Next, Add to Queue, Like, Download, Album, Artist, AI Summary).
pub fn attach_song_context_menu(
    widget: &impl IsA<gtk4::Widget>,
    song: Song,
    lang: Lang,
    cmd_tx: async_channel::Sender<UiCommand>,
) {
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    let parent_weak = widget.as_ref().downgrade();
    gesture.connect_pressed(move |_, _n, x, y| {
        let Some(parent) = parent_weak.upgrade() else {
            return;
        };
        let s = strings(lang);
        let pop = gtk4::Popover::new();
        pop.set_parent(&parent);
        pop.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let pop_cleanup = pop.clone();
        pop.connect_closed(move |_| {
            pop_cleanup.unparent();
        });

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
        add_btn(
            s.like_song,
            UiCommand::ToggleLike(song.clone()),
            &pop,
            &cmd_tx,
        );
        if song.local_path.is_none() {
            add_btn(
                s.download_song,
                UiCommand::DownloadSong(song.clone()),
                &pop,
                &cmd_tx,
            );
        }
        add_btn(
            s.ai_start_dj_seed,
            UiCommand::OpenAiDjWithSeed(song.clone()),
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
