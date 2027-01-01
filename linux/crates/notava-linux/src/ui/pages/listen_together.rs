use crate::app::UiCommand;
use gtk4::prelude::*;
use notava_core::{strings, Lang, PartyMember, DEFAULT_JAM_SERVER};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
pub struct ListenTogetherPage {
    pub root: gtk4::ScrolledWindow,
    heading: gtk4::Label,
    subtitle: gtk4::Label,
    server_entry: gtk4::Entry,
    name_entry: gtk4::Entry,
    code_entry: gtk4::Entry,
    create_btn: gtk4::Button,
    join_btn: gtk4::Button,
    status_card: gtk4::Box,
    status_label: gtk4::Label,
    members_box: gtk4::Box,
    copy_btn: gtk4::Button,
    leave_btn: gtk4::Button,
    current_invite: Rc<RefCell<String>>,
}

impl ListenTogetherPage {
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

        let heading = gtk4::Label::new(Some(s.jam_title));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        outer.append(&heading);

        let subtitle = gtk4::Label::new(Some(s.jam_subtitle));
        subtitle.add_css_class("notava-page-subtitle");
        subtitle.set_wrap(true);
        subtitle.set_halign(gtk4::Align::Start);
        outer.append(&subtitle);

        let form = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        form.add_css_class("notava-surface-card");

        let server_entry = gtk4::Entry::new();
        server_entry.set_text(DEFAULT_JAM_SERVER);
        server_entry.set_placeholder_text(Some(s.jam_server));

        let name_entry = gtk4::Entry::new();
        name_entry.set_text("Notava Linux");
        name_entry.set_placeholder_text(Some("Display name"));

        let code_entry = gtk4::Entry::new();
        code_entry.set_placeholder_text(Some(s.jam_code_placeholder));

        let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let create_btn = gtk4::Button::with_label(s.jam_create_room);
        create_btn.add_css_class("notava-accent-btn");
        {
            let se = server_entry.clone();
            let ne = name_entry.clone();
            let tx = cmd_tx.clone();
            create_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::JamCreate {
                    server: se.text().to_string(),
                    display_name: ne.text().to_string(),
                });
            });
        }
        let join_btn = gtk4::Button::with_label(s.jam_join_room);
        join_btn.add_css_class("notava-chip");
        {
            let se = server_entry.clone();
            let ne = name_entry.clone();
            let ce = code_entry.clone();
            let tx = cmd_tx.clone();
            join_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::JamJoin {
                    server: se.text().to_string(),
                    code_or_link: ce.text().to_string(),
                    display_name: ne.text().to_string(),
                });
            });
        }
        btn_row.append(&create_btn);
        btn_row.append(&join_btn);

        form.append(&server_entry);
        form.append(&name_entry);
        form.append(&code_entry);
        form.append(&btn_row);
        outer.append(&form);

        let status_card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        status_card.add_css_class("notava-surface-card");
        status_card.set_visible(false);

        let status_label = gtk4::Label::new(Some(""));
        status_label.add_css_class("notava-shelf-title");
        status_label.set_halign(gtk4::Align::Start);
        status_label.set_selectable(true);

        let members_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        let current_invite = Rc::new(RefCell::new(String::new()));

        let room_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let copy_btn = gtk4::Button::with_label(s.jam_copy_invite);
        copy_btn.add_css_class("notava-chip");
        {
            let inv = current_invite.clone();
            copy_btn.connect_clicked(move |b| {
                let txt = inv.borrow().clone();
                if !txt.is_empty() {
                    b.display().clipboard().set_text(&txt);
                }
            });
        }
        let leave_btn = gtk4::Button::with_label(s.jam_leave_room);
        leave_btn.add_css_class("notava-chip");
        {
            let tx = cmd_tx.clone();
            leave_btn.connect_clicked(move |_| {
                let _ = tx.send_blocking(UiCommand::JamLeave);
            });
        }
        room_btns.append(&copy_btn);
        room_btns.append(&leave_btn);

        status_card.append(&status_label);
        status_card.append(&members_box);
        status_card.append(&room_btns);
        outer.append(&status_card);

        root.set_child(Some(&outer));
        Self {
            root,
            heading,
            subtitle,
            server_entry,
            name_entry,
            code_entry,
            create_btn,
            join_btn,
            status_card,
            status_label,
            members_box,
            copy_btn,
            leave_btn,
            current_invite,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.heading.set_text(s.jam_title);
        self.subtitle.set_text(s.jam_subtitle);
        self.server_entry.set_placeholder_text(Some(s.jam_server));
        self.code_entry
            .set_placeholder_text(Some(s.jam_code_placeholder));
        self.create_btn.set_label(s.jam_create_room);
        self.join_btn.set_label(s.jam_join_room);
        self.copy_btn.set_label(s.jam_copy_invite);
        self.leave_btn.set_label(s.jam_leave_room);
        let _ = &self.name_entry;
    }

    pub fn set_connected(&self, code: &str, invite_link: &str, is_host: bool) {
        self.status_card.set_visible(true);
        let role = if is_host { "Host" } else { "Member" };
        self.status_label.set_text(&format!("Room {code} ({role})"));
        *self.current_invite.borrow_mut() = invite_link.to_string();
    }

    pub fn set_members(&self, members: &[PartyMember], lang: Lang) {
        while let Some(c) = self.members_box.first_child() {
            self.members_box.remove(&c);
        }
        let h = gtk4::Label::new(Some(strings(lang).jam_members));
        h.add_css_class("notava-card-sub");
        h.set_halign(gtk4::Align::Start);
        self.members_box.append(&h);
        for m in members {
            let tag = if m.is_host { " ★" } else { "" };
            let lbl = gtk4::Label::new(Some(&format!("• {}{tag}", m.display_name)));
            lbl.set_halign(gtk4::Align::Start);
            self.members_box.append(&lbl);
        }
    }

    pub fn set_disconnected(&self) {
        self.status_card.set_visible(false);
        self.current_invite.borrow_mut().clear();
    }
}
