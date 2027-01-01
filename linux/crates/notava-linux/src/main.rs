mod app;
mod platform;
mod ui;

use app::{AppBackend, UiCommand, UiEvent};
use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use notava_core::{is_supported_audio_file, parse_invite_input, DEFAULT_JAM_SERVER};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn init_app_if_needed(
    app: &adw::Application,
    rt_handle: &tokio::runtime::Handle,
    cmd_tx_slot: &Rc<RefCell<Option<async_channel::Sender<UiCommand>>>>,
) {
    if let Some(win) = app.active_window() {
        win.set_visible(true);
        win.present();
        return;
    }

    if let Some(display) = gdk::Display::default() {
        ui::icons::install_icon_theme_dir(&display);
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(include_str!("ui/style.css"));
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let (cmd_tx, cmd_rx) = async_channel::unbounded::<UiCommand>();
    let (event_tx, event_rx) = async_channel::unbounded::<UiEvent>();

    // GTK4 calls setlocale(LC_ALL, ""), which can set LC_NUMERIC to a comma-decimal
    // locale (e.g. tr_TR.UTF-8) and cause libmpv's mpv_create() to return NULL.
    notava_audio::ensure_c_numeric_locale();

    let backend: Arc<AppBackend> =
        match AppBackend::start(rt_handle.clone(), cmd_tx.clone(), event_tx) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("Failed to initialize Notava backend: {e:#}");
                app.quit();
                return;
            }
        };

    *cmd_tx_slot.borrow_mut() = Some(cmd_tx.clone());

    let backend_cmds = backend.clone();
    rt_handle.spawn(async move {
        while let Ok(cmd) = cmd_rx.recv().await {
            backend_cmds.handle(cmd);
        }
    });

    let window = ui::window::build_main_window(app, backend, cmd_tx, event_rx);
    window.present();
}

fn handle_open_uri_or_file(cmd_tx: &async_channel::Sender<UiCommand>, file: &gio::File) {
    if let Some(path) = file.path() {
        if is_supported_audio_file(&path) {
            let _ = cmd_tx.send_blocking(UiCommand::PlayLocalFile(path));
            return;
        }
    }
    let uri = file.uri().to_string();
    if let Ok(parsed) = url::Url::parse(&uri) {
        if parsed.scheme() == "notava" {
            if let Some((code, srv)) = parse_invite_input(&uri) {
                let _ = cmd_tx.send_blocking(UiCommand::JamJoin {
                    server: srv.unwrap_or_else(|| DEFAULT_JAM_SERVER.to_string()),
                    code_or_link: code,
                    display_name: "Notava Linux".into(),
                });
            }
            return;
        }
        if let Some((_, vid)) = parsed.query_pairs().find(|(k, _)| k == "v") {
            if notava_core::Song::is_valid_yt_id(&vid) {
                let _ = cmd_tx.send_blocking(UiCommand::PlayVideoId(vid.to_string()));
                return;
            }
        }
        if let Some((_, list_id)) = parsed.query_pairs().find(|(k, _)| k == "list") {
            let bid = if list_id.starts_with("VL") {
                list_id.to_string()
            } else {
                format!("VL{list_id}")
            };
            let _ = cmd_tx.send_blocking(UiCommand::OpenAlbumOrPlaylist(bid));
        }
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime");

    // Fix High #15: HANDLES_OPEN lets .desktop Exec=notava %U open local audio files & YouTube/notava:// URLs
    let app = adw::Application::builder()
        .application_id("io.github.halildnm.Notava")
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    let cmd_tx_slot: Rc<RefCell<Option<async_channel::Sender<UiCommand>>>> =
        Rc::new(RefCell::new(None));

    {
        let rt_h = rt.handle().clone();
        let slot = cmd_tx_slot.clone();
        app.connect_activate(move |app| {
            init_app_if_needed(app, &rt_h, &slot);
        });
    }
    {
        let rt_h = rt.handle().clone();
        let slot = cmd_tx_slot.clone();
        app.connect_open(move |app, files, _hint| {
            init_app_if_needed(app, &rt_h, &slot);
            if let Some(tx) = slot.borrow().clone() {
                for f in files {
                    handle_open_uri_or_file(&tx, f);
                }
            }
        });
    }

    app.run();
}
