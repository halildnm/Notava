use crate::app::UiCommand;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_core::{strings, Lang};

#[derive(Clone)]
pub struct SettingsPage {
    pub root: adw::PreferencesPage,
    ytdlp_row: adw::ActionRow,
    tray_row: adw::SwitchRow,
    lang_row: adw::ComboRow,
    shortcuts_row: adw::ActionRow,
}

impl SettingsPage {
    pub fn new(
        cmd_tx: async_channel::Sender<UiCommand>,
        lang: Lang,
        initial_lang_setting: &str,
        minimize_to_tray: bool,
    ) -> Self {
        let s = strings(lang);
        let page = adw::PreferencesPage::new();

        let general = adw::PreferencesGroup::builder()
            .title(s.settings_general)
            .build();

        let model =
            gtk4::StringList::new(&[s.settings_lang_auto, s.settings_lang_tr, s.settings_lang_en]);
        let selected = match initial_lang_setting {
            "tr" => 1,
            "en" => 2,
            _ => 0,
        };
        let lang_row = adw::ComboRow::builder()
            .title(s.settings_language)
            .model(&model)
            .selected(selected)
            .build();
        let tx = cmd_tx.clone();
        lang_row.connect_selected_notify(move |row| {
            let val = match row.selected() {
                1 => "tr",
                2 => "en",
                _ => "auto",
            };
            let _ = tx.send_blocking(UiCommand::SetLanguageSetting(val.to_string()));
        });
        general.add(&lang_row);

        let tray_row = adw::SwitchRow::builder()
            .title(s.settings_tray)
            .subtitle(s.settings_tray_sub)
            .active(minimize_to_tray)
            .build();
        let tx = cmd_tx.clone();
        tray_row.connect_active_notify(move |row| {
            let _ = tx.send_blocking(UiCommand::SetMinimizeToTray(row.is_active()));
        });
        general.add(&tray_row);
        page.add(&general);

        let diag = adw::PreferencesGroup::builder()
            .title(s.settings_diagnostics)
            .build();
        let ytdlp_row = adw::ActionRow::builder()
            .title(s.settings_ytdlp)
            .subtitle("…")
            .build();
        let recheck = gtk4::Button::from_icon_name("view-refresh-symbolic");
        recheck.add_css_class("flat");
        recheck.set_valign(gtk4::Align::Center);
        let tx = cmd_tx.clone();
        recheck.connect_clicked(move |_| {
            let _ = tx.send_blocking(UiCommand::CheckYtDlp);
        });
        ytdlp_row.add_suffix(&recheck);
        diag.add(&ytdlp_row);

        let audio_row = adw::ActionRow::builder()
            .title(s.settings_audio_backend)
            .subtitle("libmpv · PipeWire / PulseAudio / ALSA · gapless")
            .build();
        diag.add(&audio_row);

        let shortcuts_row = adw::ActionRow::builder()
            .title(s.settings_shortcuts)
            .activatable(true)
            .build();
        let sc_btn = gtk4::Button::with_label(s.settings_shortcuts_btn);
        sc_btn.add_css_class("flat");
        sc_btn.set_valign(gtk4::Align::Center);
        shortcuts_row.add_suffix(&sc_btn);
        let parent_for_btn = shortcuts_row.clone();
        sc_btn.connect_clicked(move |_| {
            show_shortcuts_dialog(&parent_for_btn, lang);
        });
        diag.add(&shortcuts_row);
        page.add(&diag);

        let about = adw::PreferencesGroup::builder()
            .title(s.settings_about)
            .build();
        about.add(
            &adw::ActionRow::builder()
                .title(s.settings_about)
                .subtitle(s.settings_about_sub)
                .build(),
        );
        let ai_phase = notava_ai::AiCapabilities::default().phase;
        about.add(
            &adw::ActionRow::builder()
                .title(s.settings_roadmap)
                .subtitle(format!("{} ({ai_phase})", s.settings_roadmap_sub))
                .build(),
        );
        page.add(&about);

        Self {
            root: page,
            ytdlp_row,
            tray_row,
            lang_row,
            shortcuts_row,
        }
    }

    pub fn set_ytdlp_status(&self, status: Result<String, String>, lang: Lang) {
        let s = strings(lang);
        match status {
            Ok(ver) => self
                .ytdlp_row
                .set_subtitle(&format!("{} (yt-dlp {ver})", s.settings_ytdlp_ok)),
            Err(_) => self.ytdlp_row.set_subtitle(s.settings_ytdlp_missing),
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.tray_row.set_title(s.settings_tray);
        self.tray_row.set_subtitle(s.settings_tray_sub);
        self.lang_row.set_title(s.settings_language);
        self.shortcuts_row.set_title(s.settings_shortcuts);
    }
}

fn show_shortcuts_dialog(anchor: &impl IsA<gtk4::Widget>, lang: Lang) {
    let s = strings(lang);
    let dialog = adw::AlertDialog::builder()
        .heading(s.settings_shortcuts)
        .body(format!(
            "Space — {}\nCtrl+F — {}\nCtrl+L — {}\nCtrl+R — {}\nCtrl+M — {}\n← / → — {}\nShift+← / → — {}\n↑ / ↓ — {}\nEsc — {}",
            s.sc_play_pause,
            s.sc_search,
            s.sc_lyrics,
            s.sc_related,
            s.sc_mini,
            s.sc_seek,
            s.sc_prev_next,
            s.sc_volume,
            s.sc_close,
        ))
        .build();
    dialog.add_response("ok", "OK");
    dialog.present(Some(anchor));
}
