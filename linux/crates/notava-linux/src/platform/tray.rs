use crate::app::UiCommand;
use ksni::TrayMethods;
use notava_core::{strings, Lang};
use std::sync::{Arc, LazyLock, Mutex};
use tracing::{info, warn};

const NOTAVA_LOGO_PNG: &[u8] = include_bytes!("../../../../../Logo.png");

fn tray_icon_pixmap() -> ksni::Icon {
    static ICON: LazyLock<ksni::Icon> = LazyLock::new(|| {
        let img = image::load_from_memory(NOTAVA_LOGO_PNG)
            .expect("embedded Logo.png is valid")
            .resize_exact(48, 48, image::imageops::FilterType::Lanczos3);
        let mut data = img.into_rgba8().into_vec();
        for px in data.as_chunks_mut::<4>().0 {
            px.rotate_right(1); // RGBA -> ARGB
        }
        ksni::Icon {
            width: 48,
            height: 48,
            data,
        }
    });
    ICON.clone()
}

struct NotavaTray {
    lang: Lang,
    playing: bool,
    window_visible: bool,
    title: String,
    cmd_tx: async_channel::Sender<UiCommand>,
}

impl ksni::Tray for NotavaTray {
    fn id(&self) -> String {
        "io.github.halildnm.Notava".into()
    }

    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![tray_icon_pixmap()]
    }

    fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
        let _ = self.cmd_tx.send_blocking(UiCommand::ToggleMainWindow);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let s = strings(self.lang);
        let show_label = if self.window_visible {
            s.hide_window
        } else {
            s.show_window
        };
        let play_label = s.play_pause;
        vec![
            StandardItem {
                label: show_label.into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.cmd_tx.send_blocking(UiCommand::ToggleMainWindow);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: play_label.into(),
                icon_name: if self.playing {
                    "media-playback-pause-symbolic".into()
                } else {
                    "media-playback-start-symbolic".into()
                },
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.cmd_tx.send_blocking(UiCommand::TogglePause);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: s.previous.into(),
                icon_name: "media-skip-backward-symbolic".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.cmd_tx.send_blocking(UiCommand::Previous);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: s.next.into(),
                icon_name: "media-skip-forward-symbolic".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.cmd_tx.send_blocking(UiCommand::Next);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: s.mini_player.into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.cmd_tx.send_blocking(UiCommand::ToggleMiniWindow);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: s.quit.into(),
                icon_name: "application-exit-symbolic".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.cmd_tx.send_blocking(UiCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

#[derive(Clone)]
pub struct TrayHandle {
    handle: Arc<Mutex<Option<ksni::Handle<NotavaTray>>>>,
}

impl TrayHandle {
    pub fn spawn(
        rt: &tokio::runtime::Handle,
        lang: Lang,
        cmd_tx: async_channel::Sender<UiCommand>,
    ) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let slot_clone = slot.clone();
        rt.spawn(async move {
            let tray = NotavaTray {
                lang,
                playing: false,
                window_visible: true,
                title: "Notava".into(),
                cmd_tx,
            };
            match tray.spawn().await {
                Ok(h) => {
                    info!("System tray icon registered");
                    if let Ok(mut g) = slot_clone.lock() {
                        *g = Some(h);
                    }
                }
                Err(e) => {
                    warn!("System tray unavailable (no StatusNotifierWatcher?): {e}");
                }
            }
        });
        Self { handle: slot }
    }

    pub fn is_active(&self) -> bool {
        self.handle.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn update_state(
        &self,
        rt: &tokio::runtime::Handle,
        playing: bool,
        visible: bool,
        title: String,
    ) {
        let h = self.handle.lock().ok().and_then(|g| g.clone());
        if let Some(handle) = h {
            rt.spawn(async move {
                handle
                    .update(move |t| {
                        t.playing = playing;
                        t.window_visible = visible;
                        t.title = title;
                    })
                    .await;
            });
        }
    }

    pub fn update_lang(&self, rt: &tokio::runtime::Handle, lang: Lang) {
        let h = self.handle.lock().ok().and_then(|g| g.clone());
        if let Some(handle) = h {
            rt.spawn(async move {
                handle.update(move |t| t.lang = lang).await;
            });
        }
    }
}
