mod app;
mod platform;
mod ui;

use app::{AppBackend, UiCommand, UiEvent};
use gtk4::gdk;
use gtk4::prelude::*;
use libadwaita as adw;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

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

    let app = adw::Application::builder()
        .application_id("io.github.halildnm.Notava")
        .build();

    let rt_handle = rt.handle().clone();
    app.connect_activate(move |app| {
        if let Some(win) = app.active_window() {
            win.set_visible(true);
            win.present();
            return;
        }

        // Enforce dark-first Notava theme & load stylesheet
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::PreferDark);
        if let Some(display) = gdk::Display::default() {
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

        let backend_cmds = backend.clone();
        rt_handle.spawn(async move {
            while let Ok(cmd) = cmd_rx.recv().await {
                backend_cmds.handle(cmd);
            }
        });

        let window = ui::window::build_main_window(app, backend, cmd_tx, event_rx);
        window.present();
    });

    app.run();
}
