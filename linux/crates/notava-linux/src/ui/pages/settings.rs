use crate::app::UiCommand;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_ai::{AiConfig, AiProviderKind};
use notava_core::{
    ordered_browsers_for_signin, strings, AccountProfile, BrowserKind, Lang, ThemeMode, UpdateInfo,
    CURRENT_VERSION, YOUTUBE_MUSIC_LOGIN_URL,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `adw::PreferencesGroup` parses titles as Pango markup and has no `use_markup(false)` setter,
/// so every group title must be escaped to render literal `&` cleanly.
fn set_group_title_plain(group: &adw::PreferencesGroup, title: &str) {
    group.set_title(&glib::markup_escape_text(title));
}

#[derive(Clone)]
pub struct SettingsPage {
    pub root: gtk4::ScrolledWindow,
    account_group: adw::PreferencesGroup,
    account_row: adw::ActionRow,
    google_signin_btn: gtk4::Button,
    sign_out_btn: gtk4::Button,
    login_wait_row: adw::ActionRow,
    login_spinner: gtk4::Spinner,
    login_done_btn: gtk4::Button,
    login_reopen_btn: gtk4::Button,
    login_cancel_btn: gtk4::Button,
    browser_row: adw::ComboRow,
    import_browser_btn: gtk4::Button,
    paste_row: adw::ActionRow,
    paste_btn: gtk4::Button,
    backup_row: adw::ActionRow,
    export_btn: gtk4::Button,
    import_btn: gtk4::Button,
    appearance_group: adw::PreferencesGroup,
    theme_row: adw::ComboRow,
    anim_row: adw::SwitchRow,
    general_group: adw::PreferencesGroup,
    lang_row: adw::ComboRow,
    tray_row: adw::SwitchRow,
    notify_row: adw::SwitchRow,
    local_group: adw::PreferencesGroup,
    add_folder_btn: gtk4::Button,
    rescan_btn: gtk4::Button,
    ai_group: adw::PreferencesGroup,
    ai_provider_row: adw::ComboRow,
    ai_url_row: adw::EntryRow,
    ai_model_row: adw::EntryRow,
    ai_key_row: adw::PasswordEntryRow,
    ai_status_row: adw::ActionRow,
    detect_btn: gtk4::Button,
    test_btn: gtk4::Button,
    scrobble_group: adw::PreferencesGroup,
    discord_row: adw::SwitchRow,
    lb_token_row: adw::PasswordEntryRow,
    updates_group: adw::PreferencesGroup,
    update_row: adw::ActionRow,
    update_btn: gtk4::Button,
    diag_group: adw::PreferencesGroup,
    ytdlp_row: adw::ActionRow,
    audio_row: adw::ActionRow,
    shortcuts_row: adw::ActionRow,
    shortcuts_btn: gtk4::Button,
    about_row: adw::ActionRow,
    pending_update: Rc<RefCell<Option<UpdateInfo>>>,
    suppress_lang: Rc<Cell<bool>>,
    suppress_theme: Rc<Cell<bool>>,
    suppress_ai: Rc<Cell<bool>>,
    lang_cell: Rc<Cell<Lang>>,
}

impl SettingsPage {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cmd_tx: async_channel::Sender<UiCommand>,
        lang: Lang,
        lang_setting: &str,
        theme_mode: ThemeMode,
        reduce_anim: bool,
        minimize_to_tray: bool,
        notifications_enabled: bool,
        discord_rpc: bool,
        lb_token: &str,
        ai_cfg: &AiConfig,
        on_show_shortcuts: impl Fn() + 'static,
    ) -> Self {
        let lang_cell = Rc::new(Cell::new(lang));
        let s = strings(lang);
        let root = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let page = adw::PreferencesPage::new();

        // --- 1. YouTube Account & Phone Sync ---
        let account_group = adw::PreferencesGroup::new();
        set_group_title_plain(&account_group, s.settings_account);
        let account_row = adw::ActionRow::builder()
            .title(s.settings_signed_out)
            .subtitle(s.settings_google_signin_sub)
            .use_markup(false)
            .build();

        let google_signin_btn = gtk4::Button::with_label(s.settings_google_signin);
        google_signin_btn.add_css_class("notava-accent-btn");
        google_signin_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            google_signin_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::AccountStartBrowserLogin);
            });
        }

        let sign_out_btn = gtk4::Button::with_label(s.settings_sign_out);
        sign_out_btn.set_valign(gtk4::Align::Center);
        sign_out_btn.set_visible(false);
        {
            let tx = cmd_tx.clone();
            sign_out_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::AccountSignOut);
            });
        }
        account_row.add_suffix(&google_signin_btn);
        account_row.add_suffix(&sign_out_btn);
        account_group.add(&account_row);

        let login_wait_row = adw::ActionRow::builder()
            .title(s.settings_signin_waiting_title)
            .subtitle(s.settings_signin_waiting_sub)
            .use_markup(false)
            .build();
        login_wait_row.set_visible(false);
        let login_spinner = gtk4::Spinner::new();
        login_spinner.set_valign(gtk4::Align::Center);
        login_wait_row.add_prefix(&login_spinner);

        let login_done_btn = gtk4::Button::with_label(s.settings_signin_done_btn);
        login_done_btn.add_css_class("notava-accent-btn");
        login_done_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            login_done_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::AccountCompleteBrowserLogin);
            });
        }
        let login_reopen_btn = gtk4::Button::with_label(s.settings_signin_reopen_btn);
        login_reopen_btn.set_valign(gtk4::Align::Center);
        login_reopen_btn.connect_clicked(move |b| {
            let parent = b.root().and_downcast::<gtk4::Window>();
            let launcher = gtk4::UriLauncher::new(YOUTUBE_MUSIC_LOGIN_URL);
            launcher.launch(parent.as_ref(), gtk4::gio::Cancellable::NONE, |_| {});
        });
        let login_cancel_btn = gtk4::Button::with_label(s.cancel_btn);
        login_cancel_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            login_cancel_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::AccountCancelBrowserLogin);
            });
        }
        login_wait_row.add_suffix(&login_done_btn);
        login_wait_row.add_suffix(&login_reopen_btn);
        login_wait_row.add_suffix(&login_cancel_btn);
        account_group.add(&login_wait_row);

        let browsers = ordered_browsers_for_signin();
        let browser_list = if browsers.is_empty() {
            BrowserKind::ALL.to_vec()
        } else {
            browsers
        };
        let b_names: Vec<&str> = browser_list.iter().map(|b| b.display_name()).collect();
        let browser_row = adw::ComboRow::builder()
            .title(s.settings_import_browser)
            .use_markup(false)
            .model(&gtk4::StringList::new(&b_names))
            .build();
        let import_browser_btn = gtk4::Button::with_label(s.settings_import_browser);
        import_browser_btn.set_valign(gtk4::Align::Center);
        {
            let bl = browser_list.clone();
            let br = browser_row.clone();
            let tx = cmd_tx.clone();
            import_browser_btn.connect_clicked(move |_| {
                let idx = br.selected() as usize;
                if let Some(&kind) = bl.get(idx) {
                    let _ = tx.send_blocking(UiCommand::AccountImportBrowser(kind));
                }
            });
        }
        browser_row.add_suffix(&import_browser_btn);
        account_group.add(&browser_row);

        let paste_row = adw::ActionRow::builder()
            .title(s.settings_paste_cookie)
            .subtitle("Firefox / Chrome DevTools → Network → music.youtube.com → Copy as cURL")
            .use_markup(false)
            .activatable(true)
            .build();
        let paste_btn = gtk4::Button::with_label(s.settings_paste_cookie);
        paste_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            let lc = lang_cell.clone();
            paste_btn.connect_clicked(move |b| {
                let parent = b.root().and_downcast::<gtk4::Window>();
                show_cookie_paste_dialog(parent.as_ref(), &tx, lc.get());
            });
            let tx2 = cmd_tx.clone();
            let lc2 = lang_cell.clone();
            paste_row.connect_activated(move |r| {
                let parent = r.root().and_downcast::<gtk4::Window>();
                show_cookie_paste_dialog(parent.as_ref(), &tx2, lc2.get());
            });
        }
        paste_row.add_suffix(&paste_btn);
        account_group.add(&paste_row);

        let backup_row = adw::ActionRow::builder()
            .title(s.settings_backup)
            .use_markup(false)
            .build();
        let export_btn = gtk4::Button::with_label(s.settings_export_backup);
        export_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            let lc = lang_cell.clone();
            export_btn.connect_clicked(move |b| {
                let parent = b.root().and_downcast::<gtk4::Window>();
                let fd = gtk4::FileDialog::builder()
                    .title(strings(lc.get()).settings_export_backup)
                    .initial_name("notava-backup.json")
                    .build();
                let tx_c = tx.clone();
                fd.save(parent.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let _ = tx_c.send_blocking(UiCommand::ExportBackup(path));
                        }
                    }
                });
            });
        }
        let import_btn = gtk4::Button::with_label(s.settings_import_backup);
        import_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            let lc = lang_cell.clone();
            import_btn.connect_clicked(move |b| {
                let parent = b.root().and_downcast::<gtk4::Window>();
                let fd = gtk4::FileDialog::builder()
                    .title(strings(lc.get()).settings_import_backup)
                    .build();
                let tx_c = tx.clone();
                fd.open(parent.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let _ = tx_c.send_blocking(UiCommand::ImportBackup(path));
                        }
                    }
                });
            });
        }
        backup_row.add_suffix(&export_btn);
        backup_row.add_suffix(&import_btn);
        account_group.add(&backup_row);
        page.add(&account_group);

        // --- 2. Appearance ---
        let appearance_group = adw::PreferencesGroup::new();
        set_group_title_plain(&appearance_group, s.settings_appearance);
        let theme_model = gtk4::StringList::new(&[
            s.settings_theme_system,
            s.settings_theme_dark,
            s.settings_theme_light,
        ]);
        let suppress_theme = Rc::new(Cell::new(false));
        let theme_row = adw::ComboRow::builder()
            .title(s.settings_theme)
            .use_markup(false)
            .model(&theme_model)
            .selected(match theme_mode {
                ThemeMode::System => 0,
                ThemeMode::Dark => 1,
                ThemeMode::Light => 2,
            })
            .build();
        {
            let tx = cmd_tx.clone();
            let sup = suppress_theme.clone();
            theme_row.connect_selected_notify(move |r| {
                if sup.get() {
                    return;
                }
                let mode = match r.selected() {
                    1 => ThemeMode::Dark,
                    2 => ThemeMode::Light,
                    _ => ThemeMode::System,
                };
                let _ = tx.send_blocking(UiCommand::SetThemeMode(mode));
            });
        }
        appearance_group.add(&theme_row);

        let anim_row = adw::SwitchRow::builder()
            .title(s.settings_reduce_anim)
            .use_markup(false)
            .active(reduce_anim)
            .build();
        {
            let tx = cmd_tx.clone();
            anim_row.connect_active_notify(move |r| {
                let _ = tx.send_blocking(UiCommand::SetReduceAnimations(r.is_active()));
            });
        }
        appearance_group.add(&anim_row);
        page.add(&appearance_group);

        // --- 3. General ---
        let general_group = adw::PreferencesGroup::new();
        set_group_title_plain(&general_group, s.settings_general);
        let lang_model =
            gtk4::StringList::new(&[s.settings_lang_auto, s.settings_lang_tr, s.settings_lang_en]);
        let suppress_lang = Rc::new(Cell::new(false));
        let lang_row = adw::ComboRow::builder()
            .title(s.settings_language)
            .use_markup(false)
            .model(&lang_model)
            .selected(match lang_setting {
                "tr" => 1,
                "en" => 2,
                _ => 0,
            })
            .build();
        {
            let tx = cmd_tx.clone();
            let sup = suppress_lang.clone();
            lang_row.connect_selected_notify(move |r| {
                if sup.get() {
                    return;
                }
                let val = match r.selected() {
                    1 => "tr",
                    2 => "en",
                    _ => "auto",
                };
                let _ = tx.send_blocking(UiCommand::SetLanguageSetting(val.to_string()));
            });
        }
        general_group.add(&lang_row);

        let tray_row = adw::SwitchRow::builder()
            .title(s.settings_tray)
            .subtitle(s.settings_tray_sub)
            .use_markup(false)
            .active(minimize_to_tray)
            .build();
        {
            let tx = cmd_tx.clone();
            tray_row.connect_active_notify(move |r| {
                let _ = tx.send_blocking(UiCommand::SetMinimizeToTray(r.is_active()));
            });
        }
        general_group.add(&tray_row);

        let notify_row = adw::SwitchRow::builder()
            .title(s.settings_notifications)
            .subtitle(s.settings_notifications_sub)
            .use_markup(false)
            .active(notifications_enabled)
            .build();
        {
            let tx = cmd_tx.clone();
            notify_row.connect_active_notify(move |r| {
                let _ = tx.send_blocking(UiCommand::SetNotificationsEnabled(r.is_active()));
            });
        }
        general_group.add(&notify_row);
        page.add(&general_group);

        // --- 4. Local Music ---
        let local_group = adw::PreferencesGroup::new();
        set_group_title_plain(&local_group, s.settings_local_music);
        let local_row = adw::ActionRow::builder()
            .title("~/Music")
            .subtitle("MP3 · FLAC · Opus · OGG · WAV · M4A")
            .use_markup(false)
            .build();
        let add_folder_btn = gtk4::Button::with_label(s.settings_add_folder);
        add_folder_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            let lc = lang_cell.clone();
            add_folder_btn.connect_clicked(move |b| {
                let parent = b.root().and_downcast::<gtk4::Window>();
                let fd = gtk4::FileDialog::builder()
                    .title(strings(lc.get()).settings_add_folder)
                    .build();
                let tx_c = tx.clone();
                fd.select_folder(parent.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let _ = tx_c.send_blocking(UiCommand::AddLocalFolder(path));
                        }
                    }
                });
            });
        }
        let rescan_btn = gtk4::Button::with_label(s.settings_rescan);
        rescan_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            rescan_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::ScanLocalMusic);
            });
        }
        local_row.add_suffix(&add_folder_btn);
        local_row.add_suffix(&rescan_btn);
        local_group.add(&local_row);
        page.add(&local_group);

        // --- 5. Notava AI Intelligence ---
        let ai_group = adw::PreferencesGroup::new();
        set_group_title_plain(&ai_group, s.settings_ai);
        let suppress_ai = Rc::new(Cell::new(false));
        let ai_provider_row = adw::ComboRow::builder()
            .title(s.settings_ai_provider)
            .use_markup(false)
            .model(&gtk4::StringList::new(&[
                "Free (Wikipedia / MusicBrainz / Genius)",
                "Ollama (Local)",
                "Google Gemini",
                "OpenAI-Compatible",
            ]))
            .selected(match ai_cfg.provider {
                AiProviderKind::FreeKeyless => 0,
                AiProviderKind::Ollama => 1,
                AiProviderKind::Gemini => 2,
                AiProviderKind::OpenAiCompatible => 3,
            })
            .build();
        let ai_url_row = adw::EntryRow::builder()
            .title(s.settings_ai_base_url)
            .text(&ai_cfg.base_url)
            .build();
        let ai_model_row = adw::EntryRow::builder()
            .title(s.settings_ai_model)
            .text(&ai_cfg.model)
            .build();
        let ai_key_row = adw::PasswordEntryRow::builder()
            .title(s.settings_ai_key)
            .text(&ai_cfg.api_key)
            .build();
        let ai_status_row = adw::ActionRow::builder()
            .title("Notava AI")
            .subtitle("Wikipedia + MusicBrainz + Genius")
            .use_markup(false)
            .build();

        let emit_ai = {
            let pr = ai_provider_row.clone();
            let ur = ai_url_row.clone();
            let mr = ai_model_row.clone();
            let kr = ai_key_row.clone();
            let sup = suppress_ai.clone();
            let tx = cmd_tx.clone();
            Rc::new(move || {
                if sup.get() {
                    return;
                }
                let provider = match pr.selected() {
                    1 => AiProviderKind::Ollama,
                    2 => AiProviderKind::Gemini,
                    3 => AiProviderKind::OpenAiCompatible,
                    _ => AiProviderKind::FreeKeyless,
                };
                let _ = tx.send_blocking(UiCommand::SaveAiConfig(AiConfig {
                    provider,
                    base_url: ur.text().to_string(),
                    model: mr.text().to_string(),
                    api_key: kr.text().to_string(),
                }));
            })
        };
        {
            let e = emit_ai.clone();
            ai_provider_row.connect_selected_notify(move |_| e());
            let e = emit_ai.clone();
            ai_url_row.connect_changed(move |_| e());
            let e = emit_ai.clone();
            ai_model_row.connect_changed(move |_| e());
            let e = emit_ai.clone();
            ai_key_row.connect_changed(move |_| e());
        }
        let detect_btn = gtk4::Button::with_label(s.settings_ai_detect_ollama);
        detect_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            detect_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::DetectOllama);
            });
        }
        let test_btn = gtk4::Button::with_label(s.settings_ai_test);
        test_btn.set_valign(gtk4::Align::Center);
        {
            let tx = cmd_tx.clone();
            test_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::TestAiConnection);
            });
        }
        ai_status_row.add_suffix(&detect_btn);
        ai_status_row.add_suffix(&test_btn);
        ai_group.add(&ai_provider_row);
        ai_group.add(&ai_url_row);
        ai_group.add(&ai_model_row);
        ai_group.add(&ai_key_row);
        ai_group.add(&ai_status_row);
        page.add(&ai_group);

        // --- 6. Scrobbling & Discord ---
        let scrobble_group = adw::PreferencesGroup::new();
        set_group_title_plain(&scrobble_group, s.settings_scrobble);
        let discord_row = adw::SwitchRow::builder()
            .title(s.settings_discord_rpc)
            .use_markup(false)
            .active(discord_rpc)
            .build();
        {
            let tx = cmd_tx.clone();
            discord_row.connect_active_notify(move |r| {
                let _ = tx.send_blocking(UiCommand::SetDiscordRpc(r.is_active()));
            });
        }
        let lb_token_row = adw::PasswordEntryRow::builder()
            .title(s.settings_listenbrainz)
            .text(lb_token)
            .build();
        {
            let tx = cmd_tx.clone();
            lb_token_row.connect_changed(move |r| {
                let _ = tx.send_blocking(UiCommand::SetListenBrainzToken(r.text().to_string()));
            });
        }
        scrobble_group.add(&discord_row);
        scrobble_group.add(&lb_token_row);
        page.add(&scrobble_group);

        // --- 7. Software Updates ---
        let updates_group = adw::PreferencesGroup::new();
        set_group_title_plain(&updates_group, s.settings_updates);
        let update_row = adw::ActionRow::builder()
            .title(s.settings_about)
            .subtitle(format!("v{CURRENT_VERSION}"))
            .use_markup(false)
            .build();
        let update_btn = gtk4::Button::with_label(s.update_check_btn);
        update_btn.set_valign(gtk4::Align::Center);
        update_row.add_suffix(&update_btn);
        updates_group.add(&update_row);
        page.add(&updates_group);

        // --- 8. System & Diagnostics ---
        let diag_group = adw::PreferencesGroup::new();
        set_group_title_plain(&diag_group, s.settings_diagnostics);
        let ytdlp_row = adw::ActionRow::builder()
            .title(s.settings_ytdlp)
            .subtitle("…")
            .use_markup(false)
            .build();
        let audio_row = adw::ActionRow::builder()
            .title(s.settings_audio_backend)
            .subtitle("libmpv · pipewire / pulse / alsa · Gapless + 7-Band EQ")
            .use_markup(false)
            .build();
        let shortcuts_row = adw::ActionRow::builder()
            .title(s.settings_shortcuts)
            .use_markup(false)
            .activatable(true)
            .build();
        let shortcuts_btn = gtk4::Button::with_label(s.settings_shortcuts_btn);
        shortcuts_btn.set_valign(gtk4::Align::Center);
        let cb_rc: Rc<dyn Fn()> = Rc::new(on_show_shortcuts);
        {
            let cb = cb_rc.clone();
            shortcuts_btn.connect_clicked(move |_| cb());
            let cb2 = cb_rc.clone();
            shortcuts_row.connect_activated(move |_| cb2());
        }
        shortcuts_row.add_suffix(&shortcuts_btn);
        diag_group.add(&ytdlp_row);
        diag_group.add(&audio_row);
        diag_group.add(&shortcuts_row);
        page.add(&diag_group);

        let about_group = adw::PreferencesGroup::new();
        let about_row = adw::ActionRow::builder()
            .title(format!("{} v{CURRENT_VERSION}", s.settings_about))
            .subtitle(s.settings_about_sub)
            .use_markup(false)
            .build();
        about_group.add(&about_row);
        page.add(&about_group);

        root.set_child(Some(&page));
        Self {
            root,
            account_group,
            account_row,
            google_signin_btn,
            sign_out_btn,
            login_wait_row,
            login_spinner,
            login_done_btn,
            login_reopen_btn,
            login_cancel_btn,
            browser_row,
            import_browser_btn,
            paste_row,
            paste_btn,
            backup_row,
            export_btn,
            import_btn,
            appearance_group,
            theme_row,
            anim_row,
            general_group,
            lang_row,
            tray_row,
            notify_row,
            local_group,
            add_folder_btn,
            rescan_btn,
            ai_group,
            ai_provider_row,
            ai_url_row,
            ai_model_row,
            ai_key_row,
            ai_status_row,
            detect_btn,
            test_btn,
            scrobble_group,
            discord_row,
            lb_token_row,
            updates_group,
            update_row,
            update_btn,
            diag_group,
            ytdlp_row,
            audio_row,
            shortcuts_row,
            shortcuts_btn,
            about_row,
            pending_update: Rc::new(RefCell::new(None)),
            suppress_lang,
            suppress_theme,
            suppress_ai,
            lang_cell,
        }
    }

    pub fn update_button(&self) -> &gtk4::Button {
        &self.update_btn
    }

    pub fn pending_update(&self) -> Option<UpdateInfo> {
        self.pending_update.borrow().clone()
    }

    pub fn set_browser_login_waiting(&self, active: bool, browser_name: Option<&str>, lang: Lang) {
        let s = strings(lang);
        self.login_wait_row.set_visible(active);
        if active {
            self.login_wait_row
                .set_title(s.settings_signin_waiting_title);
            let sub = if let Some(b) = browser_name {
                format!("{b} — {}", s.settings_signin_waiting_sub)
            } else {
                s.settings_signin_waiting_sub.to_string()
            };
            self.login_wait_row.set_subtitle(&sub);
            self.login_spinner.start();
        } else {
            self.login_spinner.stop();
        }
    }

    pub fn set_account(&self, profile: Option<&AccountProfile>, signed_in: bool, lang: Lang) {
        let s = strings(lang);
        if signed_in {
            if let Some(p) = profile {
                self.account_row.set_title(&p.name);
                let sub = p
                    .handle
                    .as_deref()
                    .or(p.email.as_deref())
                    .unwrap_or("YouTube Music");
                self.account_row.set_subtitle(sub);
            } else {
                self.account_row.set_title("YouTube Music");
                self.account_row.set_subtitle("Connected");
            }
            self.google_signin_btn.set_visible(false);
            self.sign_out_btn.set_visible(true);
            self.set_browser_login_waiting(false, None, lang);
        } else {
            self.account_row.set_title(s.settings_signed_out);
            self.account_row.set_subtitle(s.settings_google_signin_sub);
            self.google_signin_btn.set_visible(true);
            self.sign_out_btn.set_visible(false);
        }
    }

    pub fn set_ai_status(&self, msg: &str) {
        self.ai_status_row.set_subtitle(msg);
    }

    pub fn set_ytdlp_status(&self, status: &Result<String, String>, lang: Lang) {
        let s = strings(lang);
        match status {
            Ok(info) => {
                let ver_token = info.split_whitespace().next().unwrap_or("");
                if notava_core::is_ytdlp_version_outdated(ver_token) {
                    self.ytdlp_row
                        .set_subtitle(&format!("{} ({info})", s.settings_ytdlp_outdated));
                } else {
                    self.ytdlp_row
                        .set_subtitle(&format!("{} ({info})", s.settings_ytdlp_ok));
                }
            }
            Err(_) => self.ytdlp_row.set_subtitle(s.settings_ytdlp_missing),
        }
    }

    pub fn set_update_checking(&self, lang: Lang) {
        self.update_row.set_subtitle(strings(lang).update_checking);
        self.update_btn.set_sensitive(false);
    }

    pub fn set_update_available(&self, info: UpdateInfo, lang: Lang) {
        let s = strings(lang);
        self.update_row
            .set_subtitle(&format!("{} v{}", s.update_available_prefix, info.version));
        self.update_btn.set_label(s.update_btn);
        self.update_btn.set_sensitive(true);
        *self.pending_update.borrow_mut() = Some(info);
    }

    pub fn set_update_up_to_date(&self, lang: Lang) {
        self.update_row.set_subtitle(&format!(
            "{} (v{CURRENT_VERSION})",
            strings(lang).update_up_to_date
        ));
        self.update_btn.set_label(strings(lang).update_check_btn);
        self.update_btn.set_sensitive(true);
        *self.pending_update.borrow_mut() = None;
    }

    pub fn set_update_progress(&self, msg: &str) {
        self.update_row.set_subtitle(msg);
        self.update_btn.set_sensitive(false);
    }

    pub fn set_update_failed(&self, msg: &str, lang: Lang) {
        self.update_row
            .set_subtitle(&format!("{} {msg}", strings(lang).update_failed_prefix));
        self.update_btn.set_label(strings(lang).update_check_btn);
        self.update_btn.set_sensitive(true);
    }

    pub fn update_lang(&self, lang: Lang) {
        self.lang_cell.set(lang);
        let s = strings(lang);
        set_group_title_plain(&self.account_group, s.settings_account);
        if !self.sign_out_btn.is_visible() {
            self.account_row.set_title(s.settings_signed_out);
            self.account_row.set_subtitle(s.settings_google_signin_sub);
        }
        self.google_signin_btn.set_label(s.settings_google_signin);
        self.sign_out_btn.set_label(s.settings_sign_out);
        self.login_wait_row
            .set_title(s.settings_signin_waiting_title);
        self.login_wait_row
            .set_subtitle(s.settings_signin_waiting_sub);
        self.login_done_btn.set_label(s.settings_signin_done_btn);
        self.login_reopen_btn
            .set_label(s.settings_signin_reopen_btn);
        self.login_cancel_btn.set_label(s.cancel_btn);
        self.browser_row.set_title(s.settings_import_browser);
        self.import_browser_btn.set_label(s.settings_import_browser);
        self.paste_row.set_title(s.settings_paste_cookie);
        self.paste_btn.set_label(s.settings_paste_cookie);
        self.backup_row.set_title(s.settings_backup);
        self.export_btn.set_label(s.settings_export_backup);
        self.import_btn.set_label(s.settings_import_backup);
        set_group_title_plain(&self.appearance_group, s.settings_appearance);
        self.theme_row.set_title(s.settings_theme);
        self.suppress_theme.set(true);
        let t_sel = self.theme_row.selected();
        self.theme_row.set_model(Some(&gtk4::StringList::new(&[
            s.settings_theme_system,
            s.settings_theme_dark,
            s.settings_theme_light,
        ])));
        self.theme_row.set_selected(t_sel);
        self.suppress_theme.set(false);
        self.anim_row.set_title(s.settings_reduce_anim);

        set_group_title_plain(&self.general_group, s.settings_general);
        self.lang_row.set_title(s.settings_language);
        self.suppress_lang.set(true);
        let l_sel = self.lang_row.selected();
        self.lang_row.set_model(Some(&gtk4::StringList::new(&[
            s.settings_lang_auto,
            s.settings_lang_tr,
            s.settings_lang_en,
        ])));
        self.lang_row.set_selected(l_sel);
        self.suppress_lang.set(false);

        self.tray_row.set_title(s.settings_tray);
        self.tray_row.set_subtitle(s.settings_tray_sub);
        self.notify_row.set_title(s.settings_notifications);
        self.notify_row.set_subtitle(s.settings_notifications_sub);
        set_group_title_plain(&self.local_group, s.settings_local_music);
        self.add_folder_btn.set_label(s.settings_add_folder);
        self.rescan_btn.set_label(s.settings_rescan);
        set_group_title_plain(&self.ai_group, s.settings_ai);
        self.ai_provider_row.set_title(s.settings_ai_provider);
        self.ai_url_row.set_title(s.settings_ai_base_url);
        self.ai_model_row.set_title(s.settings_ai_model);
        self.ai_key_row.set_title(s.settings_ai_key);
        self.detect_btn.set_label(s.settings_ai_detect_ollama);
        self.test_btn.set_label(s.settings_ai_test);
        set_group_title_plain(&self.scrobble_group, s.settings_scrobble);
        self.discord_row.set_title(s.settings_discord_rpc);
        self.lb_token_row.set_title(s.settings_listenbrainz);
        set_group_title_plain(&self.updates_group, s.settings_updates);
        self.update_row.set_title(s.settings_about);
        self.update_btn
            .set_label(if self.pending_update.borrow().is_some() {
                s.update_btn
            } else {
                s.update_check_btn
            });
        set_group_title_plain(&self.diag_group, s.settings_diagnostics);
        self.ytdlp_row.set_title(s.settings_ytdlp);
        self.audio_row.set_title(s.settings_audio_backend);
        self.shortcuts_row.set_title(s.settings_shortcuts);
        self.shortcuts_btn.set_label(s.settings_shortcuts_btn);
        self.about_row
            .set_title(&format!("{} v{CURRENT_VERSION}", s.settings_about));
        self.about_row.set_subtitle(s.settings_about_sub);
        let _ = &self.suppress_ai;
    }
}

fn show_cookie_paste_dialog(
    parent: Option<&gtk4::Window>,
    cmd_tx: &async_channel::Sender<UiCommand>,
    lang: Lang,
) {
    let s = strings(lang);
    let body = if lang == Lang::Tr {
        "Tarayıcında music.youtube.com adresini aç → DevTools (F12) → Network sekmesinde herhangi bir isteğe sağ tıkla → 'Copy as cURL' seç ve aşağıya yapıştır:"
    } else {
        "Open music.youtube.com in your browser → DevTools (F12) → Network tab → right-click any request → 'Copy as cURL' and paste below:"
    };
    let dialog = adw::AlertDialog::new(Some(s.settings_paste_cookie), Some(body));
    let tv = gtk4::TextView::new();
    tv.set_wrap_mode(gtk4::WrapMode::Char);
    tv.set_size_request(360, 110);
    let sw = gtk4::ScrolledWindow::builder()
        .min_content_height(110)
        .min_content_width(360)
        .child(&tv)
        .build();
    dialog.set_extra_child(Some(&sw));
    dialog.add_response("cancel", s.cancel_btn);
    dialog.add_response("signin", s.ok_btn);
    dialog.set_response_appearance("signin", adw::ResponseAppearance::Suggested);
    let tx = cmd_tx.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "signin" {
            let buf = tv.buffer();
            let raw = buf
                .text(&buf.start_iter(), &buf.end_iter(), false)
                .to_string();
            let _ = tx.send_blocking(UiCommand::AccountPasteCookie(raw));
        }
    });
    if let Some(win) = parent {
        dialog.present(Some(win));
    }
}
